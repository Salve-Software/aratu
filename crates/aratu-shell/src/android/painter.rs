//! Renders on a thread of its own, so that animations go on while the app is busy.

mod canvas;
mod compositor;
mod frame_rate;
mod helper;
mod load;
mod render_thread;
pub(super) mod state;
mod takeover;

use std::sync::{Arc, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use aratu_android::{ForeignLooper, Refresh, Window};
use aratu_render::{ChangeTracker, FrameStart, SyncStats, Viewport, WindowRenderer};
use aratu_scene::{Rgba, Scene};

use crate::view_placement::ViewPlacement;
use crate::{Backend, Error};
use render_thread::{PREWARMED, RenderThread};
use state::{
    FrameState, KeyboardSync, PresentTrigger, Shared, TimedFrame, ViewEvent, WindowReader,
    WindowState, lock,
};

const MAX_SYSTEM_WAIT: Duration = Duration::from_millis(250);

pub(super) fn drawn_ahead(backend: Backend, window: [u32; 2]) -> [u32; 2] {
    if canvas::draws_surfaces(backend) {
        aratu_surfaces::drawn_ahead(window)
    } else {
        [0, 0]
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
    pub(super) fn prewarm(display: [u32; 2]) {
        *lock(&PREWARMED) = RenderThread::new(Some(display)).ok();
    }

    pub(super) fn start(backend: Backend) -> Result<Self, Error> {
        let ready = lock(&PREWARMED).take();
        let RenderThread {
            shared,
            looper,
            thread,
        } = ready.map_or_else(|| RenderThread::new(None), Ok)?;
        lock(&shared.state).backend = backend;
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

    // Surfaces leave the window blank, so the scene goes to it before anyone reads its pixels.
    pub(super) fn read_window(&self, read: impl FnOnce() + Send + 'static) {
        lock(&self.shared.state).window_reader = WindowReader::Waiting(Box::new(read));
        self.looper.wake();
    }

    pub(super) fn stop_reading_window(&self) {
        lock(&self.shared.state).window_reader = WindowReader::None;
        self.looper.wake();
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

    // Takes frames for a window of this size that is about to come. Returns whether it can.
    pub(super) fn await_window(&self, [width, height]: [u32; 2]) -> bool {
        let mut orders = lock(&self.shared.state);
        let can_draw = canvas::draws_surfaces(orders.backend);
        if can_draw {
            (orders.size, orders.window) = ((width, height), WindowState::Awaited);
        }
        can_draw
    }

    pub(super) fn attach_window(&self, window: Window, highest_rate: f32) {
        let mut orders = lock(&self.shared.state);
        orders.size = window.size().into();
        orders.window = WindowState::Attaching(window, highest_rate);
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

    pub(super) fn heard(&self, refresh: &Refresh) {
        self.shared.heard(refresh);
    }

    pub(super) fn is_behind(&self) -> bool {
        let orders = lock(&self.shared.state);
        orders.started < orders.requested
    }

    pub(super) fn frame_latency(&self) -> Duration {
        let orders = lock(&self.shared.state);
        orders.draw_time + orders.present_time
    }

    pub(super) fn announce_frame(&self, begins: Option<Instant>) {
        lock(&self.shared.state).owed = Some(begins.unwrap_or_else(Instant::now));
    }

    pub(super) fn time_frame(&self, began: Instant) {
        lock(&self.shared.state).began = Some(began);
    }

    pub(super) fn draws_with_gpu(&self) -> bool {
        lock(&self.shared.state).draws_with_gpu
    }

    pub(super) fn take_timed_frame(&self) -> Option<TimedFrame> {
        lock(&self.shared.state).timed.take()
    }

    pub(super) fn keep_rate_high(&self) {
        lock(&self.shared.state).is_moving = true;
    }

    pub(super) fn touched(&self) {
        lock(&self.shared.state).is_touched = true;
        self.looper.wake();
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
            matches!(orders.window, WindowState::Attaching(..))
        });
        match lock(&self.shared.state).window {
            WindowState::Attached | WindowState::Awaited => FrameStart::Ready,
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
        self.tracker
            .collect(scene, viewport, Instant::now(), &mut canvas.changes)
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
            orders.owed = None;
        }
        self.looper.wake();
    }
}
