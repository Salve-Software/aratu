//! Draws in the window on a thread of its own: what moves by itself goes on while the app is busy.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError, mpsc};
use std::thread::JoinHandle;
use std::time::Duration;

use aratu_android::{Choreographer, ForeignLooper, Poll, ThreadLooper};
use aratu_render::{FrameStart, SyncStats, Viewport, WindowRenderer};
use aratu_scene::{Rgba, Scene};
use aratu_wgpu::{Acquired, Gpu, Prepared, QuadRenderer, RenderSurface, WindowBackend};

/// How long into a refresh the app may still bring the frame it owes, before one goes without it.
const GRACE: Duration = Duration::from_millis(4);
/// How long the system may be kept waiting for a frame of a window that changed.
const URGENT: Duration = Duration::from_millis(250);
/// Times a surface is asked for a frame before the next refresh is waited for.
const TRIES: usize = 3;

/// The scene as it was last told, and what to paint behind it.
struct Canvas {
    quads: QuadRenderer,
    clear: Rgba,
    draw_calls: u32,
}

/// What the app asked for, and how much of it was done.
#[derive(Default)]
struct Orders {
    asked: u64,
    drawn: u64,
    owed: bool,
    size: Option<(u32, u32)>,
    quit: bool,
}

struct Shared {
    gpu: Gpu,
    canvas: Mutex<Canvas>,
    orders: Mutex<Orders>,
    drew: Condvar,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The app's side: it tells the scene, and that there is a frame in it.
pub(super) struct Painter {
    shared: Arc<Shared>,
    looper: ForeignLooper,
    thread: JoinHandle<RenderSurface>,
    size: (u32, u32),
}

impl Painter {
    /// Hands what draws in a window to a new thread, until `stop`.
    pub(super) fn start(backend: WindowBackend) -> Result<Self, aratu_wgpu::Error> {
        let (gpu, quads, surface) = backend.split();
        let size = surface.size();
        let canvas = Canvas {
            quads,
            clear: Rgba::default(),
            draw_calls: 0,
        };
        let shared = Arc::new(Shared {
            gpu,
            canvas: Mutex::new(canvas),
            orders: Mutex::default(),
            drew: Condvar::new(),
        });
        let (ready, started) = mpsc::channel();
        let drawing = Arc::clone(&shared);
        let paint = move || {
            let looper = ThreadLooper::prepare();
            let Some(clock) = Choreographer::new() else {
                return surface;
            };
            let _ = ready.send(looper.as_foreign().clone());
            let hand = Hand {
                shared: drawing,
                surface,
                clock,
                playing: false,
                drew: false,
                ahead: false,
            };
            hand.paint(&looper)
        };
        let thread = std::thread::Builder::new().name("aratu-render".into());
        let thread = thread.spawn(paint).map_err(|_| aratu_wgpu::Error::Lost)?;
        Ok(Self {
            shared,
            looper: started.recv().map_err(|_| aratu_wgpu::Error::Lost)?,
            thread,
            size,
        })
    }

    /// Whether the thread is gone, which only a panic in it does before `stop`.
    pub(super) fn is_gone(&self) -> bool {
        self.thread.is_finished()
    }

    /// Says that the app will bring a frame on the next refresh, worth waiting a little for.
    pub(super) fn owe(&self) {
        lock(&self.shared.orders).owed = true;
    }

    /// Waits for the last frame the app brought to be drawn.
    pub(super) fn finish(&self) {
        let orders = lock(&self.shared.orders);
        let drew = &self.shared.drew;
        let _ = drew.wait_timeout_while(orders, URGENT, |orders| orders.drawn < orders.asked);
    }

    /// Lets go of the window, and gives back what draws for the next one.
    pub(super) fn stop(self) -> Option<Prepared> {
        lock(&self.shared.orders).quit = true;
        self.looper.wake();
        let format = self.thread.join().ok()?.format();
        let Shared { gpu, canvas, .. } = Arc::into_inner(self.shared)?;
        let canvas = canvas.into_inner().unwrap_or_else(PoisonError::into_inner);
        Some(Prepared::from_parts(gpu, canvas.quads, format))
    }
}

impl WindowRenderer for Painter {
    fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 || (width, height) == self.size {
            return;
        }
        self.size = (width, height);
        lock(&self.shared.orders).size = Some(self.size);
    }

    fn size(&self) -> (u32, u32) {
        self.size
    }

    fn begin(&mut self) -> FrameStart {
        match self.is_gone() {
            true => FrameStart::Skip,
            false => FrameStart::Ready,
        }
    }

    fn sync(&mut self, scene: &mut Scene, scale: f32) -> SyncStats {
        let (width, height) = self.size;
        let viewport = Viewport {
            width,
            height,
            scale,
        };
        let mut canvas = lock(&self.shared.canvas);
        canvas.quads.sync(&self.shared.gpu, scene, viewport)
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
    surface: RenderSurface,
    clock: Choreographer,
    playing: bool,
    drew: bool,
    ahead: bool,
}

impl Hand {
    /// Draws what the app brings as it comes, and every refresh while something is on its way.
    fn paint(mut self, looper: &ThreadLooper) -> RenderSurface {
        let mut waiting = false;
        loop {
            let polled = match waiting {
                true => looper.poll_once_timeout(GRACE),
                false => looper.poll_once(),
            };
            let late = waiting && matches!(polled, Ok(Poll::Timeout) | Err(_));
            let ticked = self.clock.take_tick();
            let (brought, owed) = {
                let mut orders = lock(&self.shared.orders);
                if orders.quit {
                    return self.surface;
                }
                if let Some((width, height)) = orders.size.take() {
                    self.surface.resize(&self.shared.gpu, width, height);
                }
                (orders.drawn < orders.asked, orders.owed)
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

    fn draw(&mut self) {
        let shared = &self.shared;
        let asked = lock(&shared.orders).asked;
        let fits = lock(&shared.canvas).quads.viewport().is_some_and(|told| {
            let Viewport { width, height, .. } = told;
            (width, height) == self.surface.size()
        });
        let mut tries = 0..TRIES;
        let frame = tries.find_map(|_| match self.surface.acquire(&shared.gpu) {
            Acquired::Frame(frame) => Some(Some(frame)),
            Acquired::Retry => None,
            Acquired::Skip => Some(None),
        });
        if let (true, Some(Some(frame))) = (fits, frame) {
            let mut canvas = lock(&shared.canvas);
            let clear = canvas.clear;
            canvas.draw_calls = canvas.quads.render(&shared.gpu, &frame.view, clear);
            self.playing = canvas.quads.is_playing();
            drop(canvas);
            frame.present(&shared.gpu);
        }
        self.drew = true;
        lock(&shared.orders).drawn = asked;
        shared.drew.notify_all();
        if self.playing {
            self.clock.request();
        }
    }
}
