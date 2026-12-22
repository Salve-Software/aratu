//! Draws in the window on a thread of its own: what moves by itself goes on while the app is busy.

use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use aratu_android::{Choreographer, ForeignLooper, Poll, ThreadLooper, Window, after_commit};
use aratu_render::{ChangeTracker, FrameStart, SceneChanges, SyncStats, Viewport, WindowRenderer};
use aratu_scene::{Guest, Placement, Rgba, Scene};
use aratu_vulkan::{Acquired, Frame, Gpu, QuadRenderer, RenderSurface};

use crate::Error;
use crate::seats::Seat;
use crate::trace::{self, within};

/// How long into a refresh the app may still bring the frame it owes, before one goes without it.
const GRACE: Duration = Duration::from_millis(4);
/// How long the system may be kept waiting for a frame of a window that changed.
const URGENT: Duration = Duration::from_millis(250);
/// How long a drawn frame waits for the system to take the one before, or to move the keyboard.
const PATIENCE: Duration = Duration::from_millis(100);
/// How long before the system collects what to show nothing is sent that has to go together.
const CLEAR: Duration = Duration::from_millis(3);
/// How long after the one before a frame has to come to tell what one takes, apart from others.
const APART: Duration = Duration::from_millis(100);
/// What a frame is taken to take at most: one that was held up tells nothing of the next.
const LONGEST: Duration = Duration::from_millis(50);
/// Times a surface is asked for a frame before the next refresh is waited for.
const TRIES: usize = 3;

/// What a frame is shown with: the keyboard as the app moves it, or as it is from an instant on.
#[derive(Default)]
pub(super) enum With {
    #[default]
    Nothing,
    Led {
        refresh: Duration,
        moves: Box<dyn FnOnce() + Send>,
    },
    Followed(Instant),
}

/// What the app tells the thread: what is new in the scene, what is behind it and shown with it.
#[derive(Default)]
struct Canvas {
    changes: SceneChanges,
    lost: bool,
    clear: Rgba,
    with: With,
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

/// What became of a guest: it is there, with nothing drawn yet, it has something to show, or it left.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Fate {
    Came,
    Drew,
    Left,
}

/// What puts the views of the guests, by their numbers, where a frame has them.
type Place = Box<dyn Fn(&[(u32, Seat)]) + Send>;

/// Where the last frame has the guests, and whether their views have to go there with it.
#[derive(Default)]
struct Seats {
    seats: Vec<(u32, Seat)>,
    moved: bool,
    place: Option<Place>,
}

impl Seats {
    /// Takes in where a frame has the guests, and tells if that is elsewhere.
    fn follow(&mut self, quads: &QuadRenderer) -> bool {
        let Some(viewport) = quads.viewport() else {
            return false;
        };
        let seat =
            |(guest, place): (Guest, Placement)| (guest.number, Seat::of(&guest, &place, viewport));
        let now = quads.guests().map(seat);
        if !now.eq(self.seats.iter().copied()) {
            self.seats.clear();
            self.seats.extend(quads.guests().map(seat));
            self.moved = true;
        }
        self.moved
    }

    fn settle(&mut self) {
        if std::mem::take(&mut self.moved)
            && let Some(place) = &self.place
        {
            place(&self.seats);
        }
    }
}

/// What the app asked for, and how much of it was done.
#[derive(Default)]
struct Orders {
    asked: u64,
    taken: u64,
    drawn: u64,
    begun: Option<Instant>,
    takes: Duration,
    settles: Duration,
    held: Option<Held>,
    sent: u64,
    collected: u64,
    collected_at: Option<Instant>,
    owed: bool,
    hurried: bool,
    showing: Showing,
    size: (u32, u32),
    fates: Vec<(u32, Fate)>,
    quit: bool,
    failure: Option<Error>,
    on_screen: Option<Box<dyn FnOnce() + Send>>,
}

/// A frame that waits for the keyboard: to be moved for it, or to be there from an instant on; or for
/// nothing but to be shown at once with the views of guests.
enum Held {
    Led,
    Followed(Instant),
    Guests,
}

/// What the threads share; who holds more than one of these takes the surface first.
#[derive(Default)]
struct Shared {
    surface: Mutex<Option<RenderSurface>>,
    canvas: Mutex<Canvas>,
    seats: Mutex<Seats>,
    orders: Mutex<Orders>,
    done: Condvar,
}

impl Shared {
    /// Shows the frame that waits, if nobody did, with the views of guests where it has them, and
    /// learns how long that takes.
    fn show_held(&self) {
        let mut surface = lock(&self.surface);
        if lock(&self.orders).held.take().is_none() {
            return;
        }
        let began = Instant::now();
        let surface = surface.as_mut();
        let shown = surface.map_or(Ok(()), RenderSurface::present_awaited);
        lock(&self.seats).settle();
        let mut orders = lock(&self.orders);
        orders.settles = lately(orders.settles, began.elapsed());
        orders.failure = shown.err().map(Error::from).or(orders.failure.take());
        drop(orders);
        self.done.notify_all();
    }
}

/// How long something takes of late; one time that was held up tells little of the next.
fn lately(before: Duration, took: Duration) -> Duration {
    let took = took.min(LONGEST);
    match before {
        Duration::ZERO => took,
        before => (before * 3 + took) / 4,
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Shows the frame that waits on the thread that moves the keyboard: nothing comes between the two.
pub(super) struct Cue(Arc<Shared>);

impl Cue {
    /// The app is about to move the keyboard, or the system did for a refresh.
    pub(super) fn give(&self, refresh: Option<Instant>) {
        let due = match (&lock(&self.0.orders).held, refresh) {
            (Some(Held::Led), None) => true,
            (Some(Held::Followed(from)), Some(refresh)) => refresh >= *from,
            _ => false,
        };
        if due {
            self.0.show_held();
        }
    }
}

/// Notes that the system took what was `sent`, once it has collected so many times.
fn collect(shared: Arc<Shared>, sent: u64, times: usize) {
    after_commit(move || {
        if times > 1 {
            return collect(shared, sent, times - 1);
        }
        let mut orders = lock(&shared.orders);
        orders.collected = orders.collected.max(sent);
        orders.collected_at = Some(Instant::now());
        let first = orders.on_screen.take();
        drop(orders);
        shared.done.notify_all();
        if let Some(first) = first {
            first();
        }
    });
}

/// The thread while nobody waits for it, with what it sends once it can be woken.
struct Starting {
    shared: Arc<Shared>,
    looper: Receiver<ForeignLooper>,
    thread: JoinHandle<()>,
}

/// The one that was started with the process, for the first activity to take.
static READY: Mutex<Option<Starting>> = Mutex::new(None);

impl Starting {
    fn new() -> Result<Self, Error> {
        let shared = Arc::<Shared>::default();
        let (ready, looper) = channel();
        let drawing = Arc::clone(&shared);
        let paint = move || {
            let looper = ThreadLooper::prepare();
            let _ = ready.send(looper.as_foreign().clone());
            let made = within(c"prepare", || {
                Gpu::new().and_then(|gpu| QuadRenderer::new(&gpu))
            });
            let Some(clock) = Choreographer::new() else {
                return;
            };
            let hand = Hand {
                shared: drawing,
                quads: made.ok(),
                hosted: Vec::new(),
                changes: SceneChanges::default(),
                clock,
                playing: false,
                drew: false,
                ahead: false,
                drawn_at: None,
                queued: 0,
                trust: PATIENCE,
            };
            hand.paint(&looper);
        };
        let thread = std::thread::Builder::new().name("aratu-render".into());
        let thread = thread.spawn(paint).map_err(|_| Error::Painter)?;
        Ok(Self {
            shared,
            looper,
            thread,
        })
    }
}

/// The app's side: it tells what is new in the scene, and that there is a frame in it.
pub(super) struct Painter {
    shared: Arc<Shared>,
    serials: Vec<(u32, i64)>,
    given: i64,
    told: ChangeTracker,
    with: With,
    looper: ForeignLooper,
    thread: Option<JoinHandle<()>>,
}

impl Painter {
    /// Starts the thread, which gets the GPU ready by itself, before there is an activity.
    pub(super) fn get_ready() {
        *lock(&READY) = Starting::new().ok();
    }

    /// Takes the thread that was started with the process, or starts one.
    pub(super) fn start() -> Result<Self, Error> {
        let ready = lock(&READY).take();
        let Starting {
            shared,
            looper,
            thread,
        } = ready.map_or_else(Starting::new, Ok)?;
        Ok(Self {
            shared,
            serials: Vec::new(),
            given: 0,
            told: ChangeTracker::default(),
            with: With::Nothing,
            looper: looper.recv().map_err(|_| Error::Painter)?,
            thread: Some(thread),
        })
    }

    pub(super) fn cue(&self) -> Cue {
        Cue(Arc::clone(&self.shared))
    }

    fn is_gone(&self) -> bool {
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }

    /// Why nothing is drawn any more, when something went wrong.
    pub(super) fn failure(&self) -> Option<Error> {
        let failure = lock(&self.shared.orders).failure.take();
        failure.or_else(|| self.is_gone().then_some(Error::Painter))
    }

    /// Calls `then` once the system has taken the next frame drawn, from a thread of its own.
    pub(super) fn once_on_screen(&self, then: impl FnOnce() + Send + 'static) {
        lock(&self.shared.orders).on_screen = Some(Box::new(then));
    }

    /// Has the views of guests put by `place` where each frame that moves them has them, from the
    /// thread that shows it.
    pub(super) fn place_guests_by(&self, place: impl Fn(&[(u32, Seat)]) + Send + 'static) {
        lock(&self.shared.seats).place = Some(Box::new(place));
    }

    /// A guest of this number comes; gives what its view is told apart by from any before it.
    pub(super) fn bring_guest(&mut self, number: u32) -> i64 {
        self.given += 1;
        self.serials.push((number, self.given));
        self.tell_fate(number, Fate::Came);
        self.given
    }

    pub(super) fn leave_guest(&mut self, number: u32) {
        self.serials.retain(|(known, _)| *known != number);
        self.tell_fate(number, Fate::Left);
    }

    /// A view has something to show: the frame gets a hole for it, unless it left meanwhile.
    pub(super) fn guest_drew(&mut self, serial: i64) {
        let known = self.serials.iter().find(|(_, known)| *known == serial);
        if let Some((number, _)) = known {
            self.tell_fate(*number, Fate::Drew);
            self.present();
        }
    }

    fn tell_fate(&self, number: u32, fate: Fate) {
        lock(&self.shared.orders).fates.push((number, fate));
    }

    /// Hands a window over to be drawn in, without waiting for it to be ready.
    pub(super) fn show(&self, window: Window) {
        let mut orders = lock(&self.shared.orders);
        orders.size = window.size().into();
        orders.showing = Showing::Coming(window);
        drop(orders);
        self.looper.wake();
    }

    /// Takes the window back, and what the GPU held for it: the next frame brings that back.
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

    /// The refresh the next frame is begun at, and what it is shown with.
    pub(super) fn begin_at(&mut self, refresh: Instant, with: With) {
        lock(&self.shared.orders).begun = Some(refresh);
        self.with = with;
    }

    /// Has the keyboard moved even if there was nothing to draw for it.
    pub(super) fn end(&mut self) {
        if let with @ With::Led { .. } = std::mem::take(&mut self.with) {
            lock(&self.shared.canvas).with = with;
            self.present();
        }
    }

    /// Whether the thread has yet to begin the last frame the app brought.
    pub(super) fn is_behind(&self) -> bool {
        let orders = lock(&self.shared.orders);
        orders.taken < orders.asked
    }

    /// How long after its refresh a frame is ready to be shown, of late.
    pub(super) fn takes(&self) -> Duration {
        let orders = lock(&self.shared.orders);
        orders.takes + orders.settles
    }

    /// Says that the app will bring a frame on the next refresh, worth waiting a little for.
    pub(super) fn owe(&self) {
        lock(&self.shared.orders).owed = true;
    }

    /// Waits for the last frame the app brought to be drawn.
    pub(super) fn finish(&self) {
        let done = &self.shared.done;
        let mut orders = lock(&self.shared.orders);
        orders.hurried = true;
        done.notify_all();
        let waited = done.wait_timeout_while(orders, URGENT, |orders| orders.drawn < orders.asked);
        waited.unwrap_or_else(PoisonError::into_inner).0.hurried = false;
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
    fn begin_frame(&mut self) -> FrameStart {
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
        let canvas = &mut *lock(&self.shared.canvas);
        if !matches!(self.with, With::Nothing) {
            canvas.with = std::mem::take(&mut self.with);
        }
        if std::mem::take(&mut canvas.lost) {
            self.told = ChangeTracker::default();
        }
        self.told.collect(scene, viewport, &mut canvas.changes)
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

/// The thread's side: all that calls the GPU, but to show a frame with the keyboard, and when.
struct Hand {
    shared: Arc<Shared>,
    quads: Option<QuadRenderer>,
    hosted: Vec<(u32, bool)>,
    changes: SceneChanges,
    clock: Choreographer,
    playing: bool,
    drew: bool,
    ahead: bool,
    drawn_at: Option<Instant>,
    queued: usize,
    trust: Duration,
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
            *lock(&self.shared.surface) = None;
            self.playing = false;
            if coming.is_none()
                && let Some(quads) = &mut self.quads
            {
                quads.free_memory();
                self.lose();
            }
            let attached = coming.map(|window| {
                let surface = within(c"attach", || self.attach(&window, size))?;
                *lock(&self.shared.surface) = Some(surface);
                Ok::<_, aratu_vulkan::Error>(())
            });
            orders = lock(&self.shared.orders);
            match attached {
                Some(Ok(())) => {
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
        let (width, height) = orders.size;
        let told = (!orders.quit).then_some((orders.drawn < orders.asked, orders.owed));
        let fates = std::mem::take(&mut orders.fates);
        drop(orders);
        for (number, fate) in fates {
            self.host(number, fate);
        }
        if let Some(surface) = &mut *lock(&self.shared.surface) {
            surface.resize(width, height);
            surface.set_translucent(!self.hosted.is_empty());
        }
        told
    }

    /// Keeps up which guests there are, and which of them have a hole.
    fn host(&mut self, number: u32, fate: Fate) {
        self.hosted.retain(|(hosted, _)| *hosted != number);
        if fate != Fate::Left {
            self.hosted.push((number, fate == Fate::Drew));
        }
        if let Some(quads) = &mut self.quads {
            quads.open(number, fate == Fate::Drew);
        }
    }

    /// Draws in `window` with what there is, or starts over with the GPU if that does not work.
    fn attach(
        &mut self,
        window: &Window,
        (width, height): (u32, u32),
    ) -> Result<RenderSurface, aratu_vulkan::Error> {
        let attach =
            |quads: &QuadRenderer| RenderSurface::new(quads, window.clone(), width, height);
        if let Some(Ok(surface)) = self.quads.as_ref().map(attach) {
            return Ok(surface);
        }
        let mut fresh = QuadRenderer::new(&Gpu::new()?)?;
        for (number, open) in &self.hosted {
            fresh.open(*number, *open);
        }
        let surface = attach(&fresh)?;
        self.quads = Some(fresh);
        self.lose();
        Ok(surface)
    }

    /// Has the app tell all of the scene again: what it told so far is not here any more.
    fn lose(&self) {
        let canvas = &mut *lock(&self.shared.canvas);
        canvas.changes.clear();
        canvas.lost = true;
    }

    fn draw(&mut self) {
        let _part = trace::part(c"draw");
        let asked = {
            let mut orders = lock(&self.shared.orders);
            orders.taken = orders.asked;
            orders.asked
        };
        let drawn = within(c"render", || self.draw_scene());
        let shown = drawn.and_then(|with| within(c"show", || self.show(with)));
        self.drew = true;
        {
            let mut orders = lock(&self.shared.orders);
            orders.drawn = asked;
            orders.failure = shown.err().map(Error::from).or(orders.failure.take());
        }
        self.shared.done.notify_all();
        if self.playing {
            self.clock.request();
        }
    }

    /// Shows the frame that was drawn, with the keyboard if it is one that makes room for it, and with
    /// the views of guests if it moves them.
    fn show(&mut self, with: With) -> Result<(), aratu_vulkan::Error> {
        let apart = self.drawn_at.replace(Instant::now());
        let apart = apart.is_none_or(|before| before.elapsed() > APART) && !self.playing;
        let queued = std::mem::take(&mut self.queued);
        let moves = lock(&self.shared.seats).moved;
        if matches!(with, With::Nothing) && !moves {
            self.queued = queued + 1;
            let mut surface = lock(&self.shared.surface);
            surface.as_mut().map_or(Ok(()), RenderSurface::present)?;
            drop(surface);
            if lock(&self.shared.orders).on_screen.is_some() {
                self.mark(1);
            }
            return match apart {
                true => self.await_frame(),
                false => Ok(()),
            };
        }
        let surface = &self.shared.surface;
        let most = lock(surface).as_ref().map_or(0, RenderSurface::max_queued);
        if queued.min(most) > 0 && !apart {
            self.mark(queued.min(most));
        }
        self.await_frame()?;
        self.await_collected();
        let patience = match with {
            With::Nothing => {
                lock(&self.shared.orders).held = Some(Held::Guests);
                Duration::ZERO
            }
            With::Led { refresh, moves } => {
                self.keep_clear(refresh);
                lock(&self.shared.orders).held = Some(Held::Led);
                moves();
                PATIENCE
            }
            With::Followed(from) => {
                let mut orders = lock(&self.shared.orders);
                let from = from - orders.settles;
                orders.held = Some(Held::Followed(from));
                from.saturating_duration_since(Instant::now()) + PATIENCE
            }
        };
        self.hold(patience, |orders| orders.held.is_some());
        self.shared.show_held();
        self.mark(1);
        Ok(())
    }

    /// Has the system tell when it has taken so many of the frames it was sent, one at a time.
    fn mark(&self, times: usize) {
        let sent = {
            let mut orders = lock(&self.shared.orders);
            orders.sent += 1;
            orders.sent
        };
        collect(Arc::clone(&self.shared), sent, times);
    }

    /// Waits out the moment the system collects what to show, or it could take one of two things.
    fn keep_clear(&self, refresh: Duration) {
        let Some(collected) = lock(&self.shared.orders).collected_at else {
            return;
        };
        let since = collected.elapsed().as_nanos() % refresh.as_nanos().max(1);
        let left = refresh.saturating_sub(Duration::from_nanos(since as u64));
        if left < CLEAR {
            std::thread::sleep(left + CLEAR / 4);
        }
    }

    /// Waits until the system took the frame before, for less each time it does not tell.
    fn await_collected(&mut self) {
        let told = self.hold(self.trust, |orders| orders.collected < orders.sent);
        self.trust = match told {
            true => PATIENCE,
            false => self.trust / 2,
        };
    }

    /// Waits as `waits` says unless the app waits for the thread, and tells if it was in time.
    fn hold(&self, patience: Duration, waits: impl Fn(&Orders) -> bool) -> bool {
        let orders = lock(&self.shared.orders);
        let held = |orders: &mut Orders| {
            let calm = matches!(orders.showing, Showing::Window) && !orders.quit;
            calm && !orders.hurried && waits(orders)
        };
        let waited = self.shared.done.wait_timeout_while(orders, patience, held);
        !waited.unwrap_or_else(PoisonError::into_inner).1.timed_out()
    }

    /// Waits until the GPU is through with the last frame, and learns how long one takes.
    fn await_frame(&self) -> Result<(), aratu_vulkan::Error> {
        let _part = trace::part(c"gpu");
        let last = self.quads.as_ref().map(QuadRenderer::last_frame);
        last.map_or(Ok(()), |last| last.wait())?;
        let mut orders = lock(&self.shared.orders);
        if let Some(begun) = orders.begun.take() {
            orders.takes = lately(orders.takes, begun.elapsed());
        }
        Ok(())
    }

    /// Draws the scene, if there is something to draw it in, and tells what to show it with.
    fn draw_scene(&mut self) -> Result<With, aratu_vulkan::Error> {
        let frame = within(c"acquire", || self.next_frame())?;
        let (with, clear) = {
            let canvas = &mut *lock(&self.shared.canvas);
            if frame.is_some() {
                std::mem::swap(&mut canvas.changes, &mut self.changes);
            }
            (std::mem::take(&mut canvas.with), canvas.clear)
        };
        if let (Some(frame), Some(quads)) = (frame, &mut self.quads) {
            let (changes, seats) = (&mut self.changes, &self.shared.seats);
            let awaited = |quads: &QuadRenderer| {
                let moves = lock(seats).follow(quads);
                moves || !matches!(with, With::Nothing)
            };
            let drawn = within(c"record", || quads.render(&frame, clear, changes, awaited))?;
            self.playing = quads.is_playing();
            lock(&self.shared.canvas).draw_calls = drawn;
        }
        Ok(with)
    }

    /// An image of the window, unless the scene was told for a window of another size.
    fn next_frame(&mut self) -> Result<Option<Frame>, aratu_vulkan::Error> {
        let Some(quads) = &self.quads else {
            return Ok(None);
        };
        let told = lock(&self.shared.canvas).changes.viewport();
        let told = told.or(quads.viewport());
        let mut surface = lock(&self.shared.surface);
        let size = told.map(|told| (told.width, told.height));
        let Some(surface) = surface
            .as_mut()
            .filter(|surface| size == Some(surface.size()))
        else {
            return Ok(None);
        };
        quads.blocking_frame().wait()?;
        for _ in 0..TRIES {
            match surface.acquire()? {
                Acquired::Frame(frame) => return Ok(Some(frame)),
                Acquired::Retry => {}
                Acquired::Skip => break,
            }
        }
        Ok(None)
    }
}
