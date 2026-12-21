//! Draws in the window on a thread of its own: what moves by itself goes on while the app is busy.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, mpsc};
use std::thread::JoinHandle;
use std::time::Duration;

use aratu_android::{Choreographer, ForeignLooper, Poll, ThreadLooper, Window};
use aratu_render::{FrameStart, SyncStats, Viewport, WindowRenderer};
use aratu_scene::{Rgba, Scene};
use aratu_vulkan::{Acquired, Gpu, QuadRenderer, RenderSurface};

use crate::Error;

/// How long into a refresh the app may still bring the frame it owes, before one goes without it.
const GRACE: Duration = Duration::from_millis(4);
/// How long the system may be kept waiting for a frame of a window that changed.
const URGENT: Duration = Duration::from_millis(250);
/// Times a surface is asked for a frame before the next refresh is waited for.
const TRIES: usize = 3;

/// The scene as it was last told, and what to paint behind it.
#[derive(Default)]
struct Canvas {
    quads: Option<QuadRenderer>,
    clear: Rgba,
    draw_calls: u32,
}

/// Where the thread is with the window it was given.
#[derive(Default)]
enum Showing {
    #[default]
    Nothing,
    Coming(Window),
    Window,
    Leaving,
}

/// What the app asked for, and how much of it was done.
#[derive(Default)]
struct Orders {
    asked: u64,
    drawn: u64,
    owed: bool,
    showing: Showing,
    size: (u32, u32),
    quit: bool,
    failure: Option<Error>,
}

#[derive(Default)]
struct Shared {
    canvas: Mutex<Canvas>,
    orders: Mutex<Orders>,
    done: Condvar,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The app's side: it tells the scene, and that there is a frame in it.
pub(super) struct Painter {
    shared: Arc<Shared>,
    looper: ForeignLooper,
    thread: Option<JoinHandle<()>>,
}

impl Painter {
    /// Starts the thread, which gets the GPU ready while there is no window yet.
    pub(super) fn start() -> Result<Self, Error> {
        let shared = Arc::<Shared>::default();
        let (ready, started) = mpsc::channel();
        let drawing = Arc::clone(&shared);
        let paint = move || {
            let looper = ThreadLooper::prepare();
            let Some(clock) = Choreographer::new() else {
                return;
            };
            let _ = ready.send(looper.as_foreign().clone());
            let made = Gpu::new().and_then(|gpu| QuadRenderer::new(&gpu));
            lock(&drawing.canvas).quads = made.ok();
            let hand = Hand {
                shared: drawing,
                surface: None,
                clock,
                playing: false,
                drew: false,
                ahead: false,
            };
            hand.paint(&looper);
        };
        let thread = std::thread::Builder::new().name("aratu-render".into());
        let thread = thread.spawn(paint).map_err(|_| Error::Painter)?;
        Ok(Self {
            shared,
            looper: started.recv().map_err(|_| Error::Painter)?,
            thread: Some(thread),
        })
    }

    fn is_gone(&self) -> bool {
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }

    /// Why nothing is drawn any more, when something went wrong.
    pub(super) fn failure(&self) -> Option<Error> {
        let failure = lock(&self.shared.orders).failure.take();
        failure.or_else(|| self.is_gone().then_some(Error::Painter))
    }

    /// Hands a window over to be drawn in, without waiting for it to be ready.
    pub(super) fn show(&self, window: Window) {
        let mut orders = lock(&self.shared.orders);
        orders.size = window.size().into();
        orders.showing = Showing::Coming(window);
        drop(orders);
        self.looper.wake();
    }

    /// Takes the window back; what draws in it stays for the next one.
    pub(super) fn hide(&self) {
        let mut orders = lock(&self.shared.orders);
        if !matches!(orders.showing, Showing::Nothing) {
            orders.showing = Showing::Leaving;
            self.looper.wake();
            self.wait_while(orders, |orders| !matches!(orders.showing, Showing::Nothing));
        }
    }

    /// Waits for the thread for as long as `busy` says and there is a thread.
    fn wait_while(&self, mut orders: MutexGuard<'_, Orders>, busy: impl Fn(&Orders) -> bool) {
        while busy(&orders) && !self.is_gone() {
            let waited = self.shared.done.wait_timeout(orders, URGENT);
            (orders, _) = waited.unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Says that the app will bring a frame on the next refresh, worth waiting a little for.
    pub(super) fn owe(&self) {
        lock(&self.shared.orders).owed = true;
    }

    /// Waits for the last frame the app brought to be drawn.
    pub(super) fn finish(&self) {
        let orders = lock(&self.shared.orders);
        let done = &self.shared.done;
        let _ = done.wait_timeout_while(orders, URGENT, |orders| orders.drawn < orders.asked);
    }
}

impl Drop for Painter {
    fn drop(&mut self) {
        lock(&self.shared.orders).quit = true;
        self.looper.wake();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl WindowRenderer for Painter {
    fn resize(&mut self, width: u32, height: u32) {
        if width > 0 && height > 0 {
            lock(&self.shared.orders).size = (width, height);
        }
    }

    fn size(&self) -> (u32, u32) {
        lock(&self.shared.orders).size
    }

    /// Waits for a window that was just handed over, and for no other.
    fn begin(&mut self) -> FrameStart {
        let orders = lock(&self.shared.orders);
        self.wait_while(orders, |orders| {
            matches!(orders.showing, Showing::Coming(_))
        });
        match lock(&self.shared.orders).showing {
            Showing::Window => FrameStart::Ready,
            _ => FrameStart::Skip,
        }
    }

    fn sync(&mut self, scene: &mut Scene, scale: f32) -> SyncStats {
        let (width, height) = self.size();
        let viewport = Viewport {
            width,
            height,
            scale,
        };
        let synced = match &mut lock(&self.shared.canvas).quads {
            Some(quads) => quads.sync(scene, viewport),
            None => Ok(SyncStats::default()),
        };
        synced.unwrap_or_else(|error| {
            lock(&self.shared.orders).failure = Some(error.into());
            SyncStats::default()
        })
    }

    fn plays_tracks(&self) -> bool {
        true
    }

    fn render(&mut self, clear: Rgba) -> u32 {
        let mut canvas = lock(&self.shared.canvas);
        canvas.clear = clear;
        canvas.draw_calls
    }

    fn present(&mut self) {
        {
            let mut orders = lock(&self.shared.orders);
            orders.asked += 1;
            orders.owed = false;
        }
        self.looper.wake();
    }
}

/// The thread's side: the window's surface, and when to draw in it.
struct Hand {
    shared: Arc<Shared>,
    surface: Option<RenderSurface>,
    clock: Choreographer,
    playing: bool,
    drew: bool,
    ahead: bool,
}

impl Hand {
    /// Draws what the app brings as it comes, and every refresh while something is on its way.
    fn paint(mut self, looper: &ThreadLooper) {
        let mut waiting = false;
        loop {
            let polled = match waiting {
                true => looper.poll_once_timeout(GRACE),
                false => looper.poll_once(),
            };
            let late = waiting && matches!(polled, Ok(Poll::Timeout) | Err(_));
            let ticked = self.clock.take_tick().is_some();
            let Some((brought, owed)) = self.follow_orders() else {
                return;
            };
            let already = match ticked {
                true => std::mem::take(&mut self.drew),
                false => self.drew,
            };
            if brought {
                self.ahead |= self.playing && already && !ticked;
                waiting = false;
                self.draw();
            } else if late || (ticked && self.playing) {
                let skipped = ticked && std::mem::take(&mut self.ahead);
                waiting = ticked && owed && !skipped;
                if skipped || waiting {
                    self.clock.request();
                } else {
                    self.draw();
                }
            }
        }
    }

    /// Takes and leaves windows; tells if a frame was brought and if one is owed, until the end.
    fn follow_orders(&mut self) -> Option<(bool, bool)> {
        let mut orders = lock(&self.shared.orders);
        loop {
            let coming = match &orders.showing {
                Showing::Coming(window) => Some(window.clone()),
                Showing::Leaving => None,
                Showing::Nothing | Showing::Window => break,
            };
            let size = orders.size;
            drop(orders);
            self.surface = None;
            self.playing = false;
            let attached = coming.map(|window| self.attach(&window, size));
            orders = lock(&self.shared.orders);
            match attached {
                Some(Ok(surface)) => {
                    self.surface = Some(surface);
                    if matches!(orders.showing, Showing::Coming(_)) {
                        orders.showing = Showing::Window;
                    }
                }
                Some(Err(error)) => {
                    orders.failure = Some(error.into());
                    orders.showing = Showing::Nothing;
                }
                None => orders.showing = Showing::Nothing,
            }
            self.shared.done.notify_all();
        }
        if let Some(surface) = &mut self.surface {
            surface.resize(orders.size.0, orders.size.1);
        }
        (!orders.quit).then_some((orders.drawn < orders.asked, orders.owed))
    }

    /// Draws in `window` with what there is, or starts over with the GPU if that does not work.
    fn attach(
        &self,
        window: &Window,
        (width, height): (u32, u32),
    ) -> Result<RenderSurface, aratu_vulkan::Error> {
        let quads = &mut lock(&self.shared.canvas).quads;
        let attach =
            |quads: &mut QuadRenderer| RenderSurface::new(quads, window.clone(), width, height);
        if let Some(Ok(surface)) = quads.as_mut().map(attach) {
            return Ok(surface);
        }
        let mut fresh = QuadRenderer::new(&Gpu::new()?)?;
        let surface = attach(&mut fresh)?;
        *quads = Some(fresh);
        Ok(surface)
    }

    fn draw(&mut self) {
        let asked = lock(&self.shared.orders).asked;
        let drawn = self.draw_scene();
        self.drew = true;
        {
            let mut orders = lock(&self.shared.orders);
            orders.drawn = asked;
            orders.failure = drawn.err().map(Error::from).or(orders.failure.take());
        }
        self.shared.done.notify_all();
        if self.playing {
            self.clock.request();
        }
    }

    /// Draws the scene and shows it, unless it was told for a window of another size.
    fn draw_scene(&mut self) -> Result<(), aratu_vulkan::Error> {
        let Some(surface) = &mut self.surface else {
            return Ok(());
        };
        let backlog = {
            let canvas = lock(&self.shared.canvas);
            let told = canvas.quads.as_ref().filter(|quads| {
                let told = quads.viewport().map(|told| (told.width, told.height));
                told == Some(surface.size())
            });
            told.map(QuadRenderer::backlog)
        };
        let Some(backlog) = backlog else {
            return Ok(());
        };
        backlog.wait()?;
        for _ in 0..TRIES {
            let frame = match surface.acquire()? {
                Acquired::Frame(frame) => frame,
                Acquired::Retry => continue,
                Acquired::Skip => break,
            };
            if let canvas = &mut *lock(&self.shared.canvas)
                && let Some(quads) = &mut canvas.quads
            {
                canvas.draw_calls = quads.render(&frame, canvas.clear)?;
                self.playing = quads.is_playing();
            }
            return surface.present();
        }
        Ok(())
    }
}
