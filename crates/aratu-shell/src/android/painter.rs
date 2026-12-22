//! Renders on a thread of its own, so that animations go on while the app is busy.

use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use aratu_android::{Choreographer, ForeignLooper, Poll, ThreadLooper, Window, after_commit};
use aratu_render::{ChangeTracker, FrameStart, SceneChanges, SyncStats, Viewport, WindowRenderer};
use aratu_scene::{Guest, Placement, Rgba, Scene};
use aratu_vulkan::{Acquired, Frame, Gpu, QuadRenderer, RenderSurface};

use crate::Error;
use crate::seats::ViewPlacement;
use crate::trace::{self, in_span};

const OWED_FRAME_GRACE: Duration = Duration::from_millis(4);
const MAX_SYSTEM_WAIT: Duration = Duration::from_millis(250);
const MAX_COLLECT_WAIT: Duration = Duration::from_millis(100);
const COLLECT_MARGIN: Duration = Duration::from_millis(3);
const ISOLATED_AFTER: Duration = Duration::from_millis(100);
const MAX_SAMPLE: Duration = Duration::from_millis(50);
const ACQUIRE_ATTEMPTS: usize = 3;

#[derive(Default)]
pub(super) enum KeyboardSync {
    #[default]
    None,
    Driven {
        refresh: Duration,
        moves: Box<dyn FnOnce() + Send>,
    },
    Observed(Instant),
}

#[derive(Default)]
struct FrameContent {
    changes: SceneChanges,
    needs_full_scene: bool,
    clear: Rgba,
    keyboard: KeyboardSync,
    draw_calls: u32,
}

#[derive(Default)]
enum WindowState {
    #[default]
    Detached,
    Attaching(Window),
    Attached,
    Detaching,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ViewEvent {
    Added,
    Drawn,
    Removed,
}

type PlaceViews = Box<dyn Fn(&[(u32, ViewPlacement)]) + Send>;

#[derive(Default)]
struct ViewPlacements {
    placements: Vec<(u32, ViewPlacement)>,
    changed: bool,
    place_views: Option<PlaceViews>,
}

impl ViewPlacements {
    fn update(&mut self, quads: &QuadRenderer) -> bool {
        let Some(viewport) = quads.viewport() else {
            return false;
        };
        let seat = |(guest, place): (Guest, Placement)| {
            (guest.number, ViewPlacement::new(&guest, &place, viewport))
        };
        let now = quads.guests().map(seat);
        if !now.eq(self.placements.iter().copied()) {
            self.placements.clear();
            self.placements.extend(quads.guests().map(seat));
            self.changed = true;
        }
        self.changed
    }

    fn apply(&mut self) {
        if std::mem::take(&mut self.changed)
            && let Some(place) = &self.place_views
        {
            place(&self.placements);
        }
    }
}

#[derive(Default)]
struct FrameState {
    requested: u64,
    started: u64,
    finished: u64,
    refresh: Option<Instant>,
    draw_time: Duration,
    present_time: Duration,
    held: Option<HeldFrame>,
    marks_sent: u64,
    marks_collected: u64,
    collected_at: Option<Instant>,
    is_owed: bool,
    is_urgent: bool,
    window: WindowState,
    size: (u32, u32),
    view_events: Vec<(u32, ViewEvent)>,
    quit: bool,
    failure: Option<Error>,
    on_first_frame: Option<Box<dyn FnOnce() + Send>>,
}

enum HeldFrame {
    Driven,
    Observed(Instant),
    NativeViews,
}

#[derive(Default)]
struct Shared {
    surface: Mutex<Option<RenderSurface>>,
    content: Mutex<FrameContent>,
    placements: Mutex<ViewPlacements>,
    state: Mutex<FrameState>,
    done: Condvar,
}

impl Shared {
    fn present_held(&self) {
        let mut surface = lock(&self.surface);
        if lock(&self.state).held.take().is_none() {
            return;
        }
        let began = Instant::now();
        let surface = surface.as_mut();
        let shown = surface.map_or(Ok(()), RenderSurface::present_awaited);
        lock(&self.placements).apply();
        let mut orders = lock(&self.state);
        orders.present_time = smoothed(orders.present_time, began.elapsed());
        orders.failure = shown.err().map(Error::from).or(orders.failure.take());
        drop(orders);
        self.done.notify_all();
    }
}

fn smoothed(before: Duration, took: Duration) -> Duration {
    let took = took.min(MAX_SAMPLE);
    match before {
        Duration::ZERO => took,
        before => (before * 3 + took) / 4,
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(super) struct PresentTrigger(Arc<Shared>);

impl PresentTrigger {
    pub(super) fn keyboard_moved(&self, refresh: Option<Instant>) {
        let due = match (&lock(&self.0.state).held, refresh) {
            (Some(HeldFrame::Driven), None) => true,
            (Some(HeldFrame::Observed(from)), Some(refresh)) => refresh >= *from,
            _ => false,
        };
        if due {
            self.0.present_held();
        }
    }
}

fn notify_collected(shared: Arc<Shared>, sent: u64, times: usize) {
    after_commit(move || {
        if times > 1 {
            return notify_collected(shared, sent, times - 1);
        }
        let mut orders = lock(&shared.state);
        orders.marks_collected = orders.marks_collected.max(sent);
        orders.collected_at = Some(Instant::now());
        let first = orders.on_first_frame.take();
        drop(orders);
        shared.done.notify_all();
        if let Some(first) = first {
            first();
        }
    });
}

struct RenderThread {
    shared: Arc<Shared>,
    looper: Receiver<ForeignLooper>,
    thread: JoinHandle<()>,
}

static PREWARMED: Mutex<Option<RenderThread>> = Mutex::new(None);

impl RenderThread {
    fn new() -> Result<Self, Error> {
        let shared = Arc::<Shared>::default();
        let (ready, looper) = channel();
        let drawing = Arc::clone(&shared);
        let paint = move || {
            let looper = ThreadLooper::prepare();
            let _ = ready.send(looper.as_foreign().clone());
            let made = in_span(c"prepare", || {
                Gpu::new().and_then(|gpu| QuadRenderer::new(&gpu))
            });
            let Some(clock) = Choreographer::new() else {
                return;
            };
            let hand = PaintLoop {
                shared: drawing,
                renderer: made.ok(),
                native_views: Vec::new(),
                changes: SceneChanges::default(),
                clock,
                is_playing: false,
                drew_this_refresh: false,
                is_frame_ahead: false,
                drawn_at: None,
                queued: 0,
                collect_timeout: MAX_COLLECT_WAIT,
            };
            hand.run(&looper);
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

pub(super) struct Painter {
    shared: Arc<Shared>,
    serials: Vec<(u32, i64)>,
    last_serial: i64,
    tracker: ChangeTracker,
    keyboard: KeyboardSync,
    looper: ForeignLooper,
    thread: Option<JoinHandle<()>>,
}

impl Painter {
    pub(super) fn prewarm() {
        *lock(&PREWARMED) = RenderThread::new().ok();
    }

    pub(super) fn start() -> Result<Self, Error> {
        let ready = lock(&PREWARMED).take();
        let RenderThread {
            shared,
            looper,
            thread,
        } = ready.map_or_else(RenderThread::new, Ok)?;
        Ok(Self {
            shared,
            serials: Vec::new(),
            last_serial: 0,
            tracker: ChangeTracker::default(),
            keyboard: KeyboardSync::None,
            looper: looper.recv().map_err(|_| Error::Painter)?,
            thread: Some(thread),
        })
    }

    pub(super) fn present_trigger(&self) -> PresentTrigger {
        PresentTrigger(Arc::clone(&self.shared))
    }

    fn is_gone(&self) -> bool {
        self.thread.as_ref().is_none_or(JoinHandle::is_finished)
    }

    pub(super) fn failure(&self) -> Option<Error> {
        let failure = lock(&self.shared.state).failure.take();
        failure.or_else(|| self.is_gone().then_some(Error::Painter))
    }

    pub(super) fn on_first_frame(&self, then: impl FnOnce() + Send + 'static) {
        lock(&self.shared.state).on_first_frame = Some(Box::new(then));
    }

    pub(super) fn set_view_placer(&self, place: impl Fn(&[(u32, ViewPlacement)]) + Send + 'static) {
        lock(&self.shared.placements).place_views = Some(Box::new(place));
    }

    pub(super) fn add_view(&mut self, number: u32) -> i64 {
        self.last_serial += 1;
        self.serials.push((number, self.last_serial));
        self.push_view_event(number, ViewEvent::Added);
        self.last_serial
    }

    pub(super) fn remove_view(&mut self, number: u32) {
        self.serials.retain(|(known, _)| *known != number);
        self.push_view_event(number, ViewEvent::Removed);
    }

    pub(super) fn view_drawn(&mut self, serial: i64) {
        let known = self.serials.iter().find(|(_, known)| *known == serial);
        if let Some((number, _)) = known {
            self.push_view_event(*number, ViewEvent::Drawn);
            self.present();
        }
    }

    fn push_view_event(&self, number: u32, fate: ViewEvent) {
        lock(&self.shared.state).view_events.push((number, fate));
    }

    pub(super) fn attach_window(&self, window: Window) {
        let mut orders = lock(&self.shared.state);
        orders.size = window.size().into();
        orders.window = WindowState::Attaching(window);
        drop(orders);
        self.looper.wake();
    }

    pub(super) fn detach_window(&self) {
        let mut orders = lock(&self.shared.state);
        if !matches!(orders.window, WindowState::Detached) {
            orders.window = WindowState::Detaching;
            self.looper.wake();
            self.wait_while(orders, |orders| {
                !matches!(orders.window, WindowState::Detached)
            });
        }
    }

    fn wait_while(
        &self,
        mut orders: MutexGuard<'_, FrameState>,
        busy: impl Fn(&FrameState) -> bool,
    ) {
        while busy(&orders) && !self.is_gone() {
            let waited = self.shared.done.wait_timeout(orders, MAX_SYSTEM_WAIT);
            (orders, _) = waited.unwrap_or_else(PoisonError::into_inner);
        }
    }

    pub(super) fn begin_refresh(&mut self, refresh: Instant, with: KeyboardSync) {
        lock(&self.shared.state).refresh = Some(refresh);
        self.keyboard = with;
    }

    pub(super) fn flush_keyboard(&mut self) {
        if let with @ KeyboardSync::Driven { .. } = std::mem::take(&mut self.keyboard) {
            lock(&self.shared.content).keyboard = with;
            self.present();
        }
    }

    pub(super) fn is_behind(&self) -> bool {
        let orders = lock(&self.shared.state);
        orders.started < orders.requested
    }

    pub(super) fn frame_latency(&self) -> Duration {
        let orders = lock(&self.shared.state);
        orders.draw_time + orders.present_time
    }

    pub(super) fn announce_frame(&self) {
        lock(&self.shared.state).is_owed = true;
    }

    pub(super) fn wait_for_frame(&self) {
        let done = &self.shared.done;
        let mut orders = lock(&self.shared.state);
        orders.is_urgent = true;
        done.notify_all();
        let waited = done.wait_timeout_while(orders, MAX_SYSTEM_WAIT, |orders| {
            orders.finished < orders.requested
        });
        waited.unwrap_or_else(PoisonError::into_inner).0.is_urgent = false;
    }
}

impl Drop for Painter {
    fn drop(&mut self) {
        lock(&self.shared.state).quit = true;
        self.looper.wake();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl WindowRenderer for Painter {
    fn resize(&mut self, width: u32, height: u32) {
        if width > 0 && height > 0 {
            lock(&self.shared.state).size = (width, height);
        }
    }

    fn size(&self) -> (u32, u32) {
        lock(&self.shared.state).size
    }

    fn begin_frame(&mut self) -> FrameStart {
        let orders = lock(&self.shared.state);
        self.wait_while(orders, |orders| {
            matches!(orders.window, WindowState::Attaching(_))
        });
        match lock(&self.shared.state).window {
            WindowState::Attached => FrameStart::Ready,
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
        let canvas = &mut *lock(&self.shared.content);
        if !matches!(self.keyboard, KeyboardSync::None) {
            canvas.keyboard = std::mem::take(&mut self.keyboard);
        }
        if std::mem::take(&mut canvas.needs_full_scene) {
            self.tracker = ChangeTracker::default();
        }
        self.tracker.collect(scene, viewport, &mut canvas.changes)
    }

    fn plays_tracks(&self) -> bool {
        true
    }

    fn render(&mut self, clear: Rgba) -> u32 {
        let mut canvas = lock(&self.shared.content);
        canvas.clear = clear;
        canvas.draw_calls
    }

    fn present(&mut self) {
        {
            let mut orders = lock(&self.shared.state);
            orders.requested += 1;
            orders.is_owed = false;
        }
        self.looper.wake();
    }
}

struct PaintLoop {
    shared: Arc<Shared>,
    renderer: Option<QuadRenderer>,
    native_views: Vec<(u32, bool)>,
    changes: SceneChanges,
    clock: Choreographer,
    is_playing: bool,
    drew_this_refresh: bool,
    is_frame_ahead: bool,
    drawn_at: Option<Instant>,
    queued: usize,
    collect_timeout: Duration,
}

impl PaintLoop {
    fn run(mut self, looper: &ThreadLooper) {
        let mut waiting = false;
        loop {
            let polled = match waiting {
                true => looper.poll_once_timeout(OWED_FRAME_GRACE),
                false => looper.poll_once(),
            };
            let late = waiting && matches!(polled, Ok(Poll::Timeout) | Err(_));
            let ticked = self.clock.take_tick().is_some();
            let Some((brought, owed)) = self.take_requests() else {
                return;
            };
            let already = match ticked {
                true => std::mem::take(&mut self.drew_this_refresh),
                false => self.drew_this_refresh,
            };
            if brought {
                self.is_frame_ahead |= self.is_playing && already && !ticked;
                waiting = false;
                self.draw();
            } else if late || (ticked && self.is_playing) {
                let skipped = ticked && std::mem::take(&mut self.is_frame_ahead);
                waiting = ticked && owed && !skipped;
                if skipped || waiting {
                    self.clock.request();
                } else {
                    self.draw();
                }
            }
        }
    }

    fn take_requests(&mut self) -> Option<(bool, bool)> {
        let mut orders = lock(&self.shared.state);
        loop {
            let coming = match &orders.window {
                WindowState::Attaching(window) => Some(window.clone()),
                WindowState::Detaching => None,
                WindowState::Detached | WindowState::Attached => break,
            };
            let size = orders.size;
            drop(orders);
            *lock(&self.shared.surface) = None;
            self.is_playing = false;
            if coming.is_none()
                && let Some(quads) = &mut self.renderer
            {
                quads.free_memory();
                self.request_full_scene();
            }
            let attached = coming.map(|window| {
                let surface = in_span(c"attach", || self.create_surface(&window, size))?;
                *lock(&self.shared.surface) = Some(surface);
                Ok::<_, aratu_vulkan::Error>(())
            });
            orders = lock(&self.shared.state);
            match attached {
                Some(Ok(())) => {
                    if matches!(orders.window, WindowState::Attaching(_)) {
                        orders.window = WindowState::Attached;
                    }
                }
                Some(Err(error)) => {
                    orders.failure = Some(error.into());
                    orders.window = WindowState::Detached;
                }
                None => orders.window = WindowState::Detached,
            }
            self.shared.done.notify_all();
        }
        let (width, height) = orders.size;
        let told = (!orders.quit).then_some((orders.finished < orders.requested, orders.is_owed));
        let fates = std::mem::take(&mut orders.view_events);
        drop(orders);
        for (number, fate) in fates {
            self.set_native_view(number, fate);
        }
        if let Some(surface) = &mut *lock(&self.shared.surface) {
            surface.resize(width, height);
            surface.set_translucent(!self.native_views.is_empty());
        }
        told
    }

    fn set_native_view(&mut self, number: u32, fate: ViewEvent) {
        self.native_views.retain(|(hosted, _)| *hosted != number);
        if fate != ViewEvent::Removed {
            self.native_views.push((number, fate == ViewEvent::Drawn));
        }
        if let Some(quads) = &mut self.renderer {
            quads.open(number, fate == ViewEvent::Drawn);
        }
    }

    fn create_surface(
        &mut self,
        window: &Window,
        (width, height): (u32, u32),
    ) -> Result<RenderSurface, aratu_vulkan::Error> {
        let attach =
            |quads: &QuadRenderer| RenderSurface::new(quads, window.clone(), width, height);
        if let Some(Ok(surface)) = self.renderer.as_ref().map(attach) {
            return Ok(surface);
        }
        let mut fresh = QuadRenderer::new(&Gpu::new()?)?;
        for (number, open) in &self.native_views {
            fresh.open(*number, *open);
        }
        let surface = attach(&fresh)?;
        self.renderer = Some(fresh);
        self.request_full_scene();
        Ok(surface)
    }

    fn request_full_scene(&self) {
        let canvas = &mut *lock(&self.shared.content);
        canvas.changes.clear();
        canvas.needs_full_scene = true;
    }

    fn draw(&mut self) {
        let _part = trace::span(c"draw");
        let asked = {
            let mut orders = lock(&self.shared.state);
            orders.started = orders.requested;
            orders.requested
        };
        let drawn = in_span(c"render", || self.draw_scene());
        let shown = drawn.and_then(|with| in_span(c"show", || self.present(with)));
        self.drew_this_refresh = true;
        {
            let mut orders = lock(&self.shared.state);
            orders.finished = asked;
            orders.failure = shown.err().map(Error::from).or(orders.failure.take());
        }
        self.shared.done.notify_all();
        if self.is_playing {
            self.clock.request();
        }
    }

    fn present(&mut self, with: KeyboardSync) -> Result<(), aratu_vulkan::Error> {
        let apart = self.drawn_at.replace(Instant::now());
        let apart =
            apart.is_none_or(|before| before.elapsed() > ISOLATED_AFTER) && !self.is_playing;
        let queued = std::mem::take(&mut self.queued);
        let moves = lock(&self.shared.placements).changed;
        if matches!(with, KeyboardSync::None) && !moves {
            self.queued = queued + 1;
            let mut surface = lock(&self.shared.surface);
            surface.as_mut().map_or(Ok(()), RenderSurface::present)?;
            drop(surface);
            if lock(&self.shared.state).on_first_frame.is_some() {
                self.mark_sent(1);
            }
            return match apart {
                true => self.wait_for_gpu(),
                false => Ok(()),
            };
        }
        let surface = &self.shared.surface;
        let most = lock(surface).as_ref().map_or(0, RenderSurface::max_queued);
        if queued.min(most) > 0 && !apart {
            self.mark_sent(queued.min(most));
        }
        self.wait_for_gpu()?;
        self.wait_for_collection();
        let patience = match with {
            KeyboardSync::None => {
                lock(&self.shared.state).held = Some(HeldFrame::NativeViews);
                Duration::ZERO
            }
            KeyboardSync::Driven { refresh, moves } => {
                self.avoid_collection(refresh);
                lock(&self.shared.state).held = Some(HeldFrame::Driven);
                moves();
                MAX_COLLECT_WAIT
            }
            KeyboardSync::Observed(from) => {
                let mut orders = lock(&self.shared.state);
                let from = from - orders.present_time;
                orders.held = Some(HeldFrame::Observed(from));
                from.saturating_duration_since(Instant::now()) + MAX_COLLECT_WAIT
            }
        };
        self.wait_while(patience, |orders| orders.held.is_some());
        self.shared.present_held();
        self.mark_sent(1);
        Ok(())
    }

    fn mark_sent(&self, times: usize) {
        let sent = {
            let mut orders = lock(&self.shared.state);
            orders.marks_sent += 1;
            orders.marks_sent
        };
        notify_collected(Arc::clone(&self.shared), sent, times);
    }

    fn avoid_collection(&self, refresh: Duration) {
        let Some(collected) = lock(&self.shared.state).collected_at else {
            return;
        };
        let since = collected.elapsed().as_nanos() % refresh.as_nanos().max(1);
        let left = refresh.saturating_sub(Duration::from_nanos(since as u64));
        if left < COLLECT_MARGIN {
            std::thread::sleep(left + COLLECT_MARGIN / 4);
        }
    }

    fn wait_for_collection(&mut self) {
        let told = self.wait_while(self.collect_timeout, |orders| {
            orders.marks_collected < orders.marks_sent
        });
        self.collect_timeout = match told {
            true => MAX_COLLECT_WAIT,
            false => self.collect_timeout / 2,
        };
    }

    fn wait_while(&self, patience: Duration, waits: impl Fn(&FrameState) -> bool) -> bool {
        let orders = lock(&self.shared.state);
        let held = |orders: &mut FrameState| {
            let calm = matches!(orders.window, WindowState::Attached) && !orders.quit;
            calm && !orders.is_urgent && waits(orders)
        };
        let waited = self.shared.done.wait_timeout_while(orders, patience, held);
        !waited.unwrap_or_else(PoisonError::into_inner).1.timed_out()
    }

    fn wait_for_gpu(&self) -> Result<(), aratu_vulkan::Error> {
        let _part = trace::span(c"gpu");
        let last = self.renderer.as_ref().map(QuadRenderer::last_frame);
        last.map_or(Ok(()), |last| last.wait())?;
        let mut orders = lock(&self.shared.state);
        if let Some(begun) = orders.refresh.take() {
            orders.draw_time = smoothed(orders.draw_time, begun.elapsed());
        }
        Ok(())
    }

    fn draw_scene(&mut self) -> Result<KeyboardSync, aratu_vulkan::Error> {
        let frame = in_span(c"acquire", || self.acquire_frame())?;
        let (with, clear) = {
            let canvas = &mut *lock(&self.shared.content);
            if frame.is_some() {
                std::mem::swap(&mut canvas.changes, &mut self.changes);
            }
            (std::mem::take(&mut canvas.keyboard), canvas.clear)
        };
        if let (Some(frame), Some(quads)) = (frame, &mut self.renderer) {
            let (changes, seats) = (&mut self.changes, &self.shared.placements);
            let awaited = |quads: &QuadRenderer| {
                let moves = lock(seats).update(quads);
                moves || !matches!(with, KeyboardSync::None)
            };
            let drawn = in_span(c"record", || quads.render(&frame, clear, changes, awaited))?;
            self.is_playing = quads.is_playing();
            lock(&self.shared.content).draw_calls = drawn;
        }
        Ok(with)
    }

    fn acquire_frame(&mut self) -> Result<Option<Frame>, aratu_vulkan::Error> {
        let Some(quads) = &self.renderer else {
            return Ok(None);
        };
        let told = lock(&self.shared.content).changes.viewport();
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
        for _ in 0..ACQUIRE_ATTEMPTS {
            match surface.acquire()? {
                Acquired::Frame(frame) => return Ok(Some(frame)),
                Acquired::Retry => {}
                Acquired::Skip => break,
            }
        }
        Ok(None)
    }
}
