//! The render thread: everything that calls the GPU.

use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use aratu_android::{Choreographer, ForeignLooper, Poll, ThreadLooper, Window};
use aratu_render::SceneChanges;
use aratu_vulkan::{Acquired, Frame, Gpu, QuadRenderer, RenderSurface};

use super::frame_rate::FrameRate;
use super::state::{
    FrameState, HeldFrame, KeyboardSync, Shared, ViewEvent, WindowState, lock, notify_collected,
    smoothed,
};
use crate::Error;
use crate::trace::{self, in_span};

const OWED_FRAME_GRACE: Duration = Duration::from_millis(4);
const MAX_COLLECT_WAIT: Duration = Duration::from_millis(100);
const COLLECT_MARGIN: Duration = Duration::from_millis(3);
const ISOLATED_AFTER: Duration = Duration::from_millis(100);
const ACQUIRE_ATTEMPTS: usize = 3;

pub(super) struct RenderThread {
    pub(super) shared: Arc<Shared>,
    pub(super) looper: Receiver<ForeignLooper>,
    pub(super) thread: JoinHandle<()>,
}

pub(super) static PREWARMED: Mutex<Option<RenderThread>> = Mutex::new(None);

impl RenderThread {
    pub(super) fn new() -> Result<Self, Error> {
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
                frame_rate: FrameRate::default(),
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

struct PaintLoop {
    shared: Arc<Shared>,
    renderer: Option<QuadRenderer>,
    native_views: Vec<(u32, bool)>,
    changes: SceneChanges,
    clock: Choreographer,
    frame_rate: FrameRate,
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
            let patience = if waiting {
                Some(OWED_FRAME_GRACE)
            } else {
                self.frame_rate.time_held()
            };
            let polled = match patience {
                Some(patience) => looper.poll_once_timeout(patience),
                None => looper.poll_once(),
            };
            let late = waiting && matches!(polled, Ok(Poll::Timeout) | Err(_));
            let ticked = self.clock.take_vsync().is_some();
            let Some((brought, owed)) = self.take_requests() else {
                return;
            };
            self.frame_rate.release_when_still();
            let already = if ticked {
                std::mem::take(&mut self.drew_this_refresh)
            } else {
                self.drew_this_refresh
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
                WindowState::Attaching(window, rate) => Some((window.clone(), *rate)),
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
            self.frame_rate = FrameRate::default();
            let attached = coming.map(|(window, highest_rate)| {
                let surface = in_span(c"attach", || self.create_surface(&window, size))?;
                *lock(&self.shared.surface) = Some(surface);
                self.frame_rate = FrameRate::of(window, highest_rate);
                Ok::<_, aratu_vulkan::Error>(())
            });
            orders = lock(&self.shared.state);
            match attached {
                Some(Ok(())) => {
                    if matches!(orders.window, WindowState::Attaching(..)) {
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
        let next = (!orders.quit).then_some((orders.finished < orders.requested, orders.is_owed));
        let events = std::mem::take(&mut orders.view_events);
        let is_moving = std::mem::take(&mut orders.is_moving);
        drop(orders);
        if is_moving || self.is_playing {
            self.frame_rate.hold();
        }
        for (number, event) in events {
            self.set_native_view(number, event);
        }
        if let Some(surface) = &mut *lock(&self.shared.surface) {
            surface.resize(width, height);
            surface.set_translucent(!self.native_views.is_empty());
        }
        next
    }

    fn set_native_view(&mut self, number: u32, event: ViewEvent) {
        self.native_views.retain(|(hosted, _)| *hosted != number);
        if event != ViewEvent::Removed {
            self.native_views.push((number, event == ViewEvent::Drawn));
        }
        if let Some(quads) = &mut self.renderer {
            quads.set_hole(number, event == ViewEvent::Drawn);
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
            fresh.set_hole(*number, *open);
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
            return if apart { self.wait_for_gpu() } else { Ok(()) };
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
                let from = from.checked_sub(orders.present_time).unwrap();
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
        let is_late = self.wait_while(self.collect_timeout, |orders| {
            orders.marks_collected < orders.marks_sent
        });
        self.collect_timeout = if is_late {
            MAX_COLLECT_WAIT
        } else {
            self.collect_timeout / 2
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
        last.map_or(Ok(()), aratu_vulkan::PendingFrame::wait)?;
        let mut orders = lock(&self.shared.state);
        if let Some(started) = orders.refresh.take() {
            orders.draw_time = smoothed(orders.draw_time, started.elapsed());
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
        let viewport = lock(&self.shared.content).changes.viewport();
        let viewport = viewport.or(quads.viewport());
        let mut surface = lock(&self.shared.surface);
        let size = viewport.map(|viewport| (viewport.width, viewport.height));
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
