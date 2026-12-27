//! The state shared by the app's thread and the render thread.

use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use aratu_android::{Refresh, Window, after_commit};
use aratu_render::SceneChanges;
use aratu_scene::{NativeViewFrame, Placement, Rgba};
use aratu_vulkan::{QuadRenderer, RenderSurface};

use super::super::frames::deadlines_of;
use super::compositor::SharedTransaction;
use crate::frame_timelines::{Timeline, Timelines};
use crate::view_placement::ViewPlacement;
use crate::{Backend, Error};

const MAX_SAMPLE: Duration = Duration::from_millis(50);

#[derive(Default)]
pub(crate) enum KeyboardSync {
    #[default]
    None,
    Driven {
        refresh: Duration,
        moves: Box<dyn FnOnce() + Send>,
    },
    Observed(Instant),
}

#[derive(Default)]
pub(super) struct FrameContent {
    pub(super) changes: SceneChanges,
    pub(super) needs_full_scene: bool,
    pub(super) clear: Rgba,
    pub(super) keyboard: KeyboardSync,
    pub(super) draw_calls: u32,
}

#[derive(Default)]
pub(super) enum WindowState {
    #[default]
    Detached,
    Awaited,
    Attaching(Window, f32),
    Attached,
    Detaching,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ViewEvent {
    Added,
    Drawn,
    Removed,
}

pub(super) type PlaceViews = Box<dyn Fn(&[(u32, ViewPlacement)]) + Send>;

#[derive(Default)]
pub(super) struct ViewPlacements {
    pub(super) placements: Vec<(u32, ViewPlacement)>,
    pub(super) changed: bool,
    pub(super) place_views: Option<PlaceViews>,
}

impl ViewPlacements {
    pub(super) fn update(&mut self, quads: &QuadRenderer) -> bool {
        let Some(viewport) = quads.viewport() else {
            return false;
        };
        let placement = |(view, place): (NativeViewFrame, Placement)| {
            (view.number, ViewPlacement::new(&view, &place, viewport))
        };
        let now = quads.native_views().map(placement);
        if !now.eq(self.placements.iter().copied()) {
            self.placements.clear();
            self.placements.extend(quads.native_views().map(placement));
            self.changed = true;
        }
        self.changed
    }

    pub(super) fn place(&mut self, quads: &QuadRenderer) {
        self.update(quads);
        self.apply();
    }

    fn apply(&mut self) {
        if std::mem::take(&mut self.changed)
            && let Some(place) = &self.place_views
        {
            place(&self.placements);
        }
    }
}

// A frame that is drawn, but not on the screen yet. The thread of the keyboard may show it.
#[derive(Default)]
pub(super) struct Screen {
    pub(super) swapchain: Option<RenderSurface>,
    pub(super) surfaces: Option<SharedTransaction>,
}

impl Screen {
    pub(super) fn max_queued(&self) -> usize {
        (self.swapchain.as_ref()).map_or(0, RenderSurface::max_queued)
    }

    fn show_with(
        &mut self,
        timeline: Option<i64>,
        present: impl FnOnce(&mut RenderSurface) -> Result<(), aratu_vulkan::Error>,
    ) -> Result<(), aratu_vulkan::Error> {
        if let Some(surfaces) = &self.surfaces {
            lock(surfaces).apply(timeline);
        }
        self.swapchain.as_mut().map_or(Ok(()), present)
    }
}

#[derive(Clone, Copy)]
pub(crate) struct TimedFrame {
    pub(crate) began: Instant,
    pub(crate) ready: Instant,
    pub(crate) is_queued: bool,
}

pub(super) type OnShown = Box<dyn FnOnce() + Send>;

#[derive(Default)]
pub(super) struct FrameNumbers {
    pub(super) requested: u64,
    pub(super) started: u64,
    pub(super) finished: u64,
    pub(super) on_shown: Option<(u64, OnShown)>,
}

impl FrameNumbers {
    pub(super) fn has_undrawn(&self) -> bool {
        self.finished < self.requested
    }

    pub(super) fn finish(&mut self, number: u64) -> Option<OnShown> {
        self.finished = number;
        let due = self.on_shown.take_if(|(awaited, _)| *awaited <= number);
        due.map(|(_, then)| then)
    }
}

#[derive(Default)]
pub(super) struct FrameTimes {
    pub(super) refresh: Option<Instant>,
    pub(super) draws_in: Duration,
    pub(super) presents_in: Duration,
    pub(super) owed: Option<Instant>,
    pub(super) began: Option<Instant>,
    pub(super) timed: Option<TimedFrame>,
}

// Told by the compositor each time that it has collected what was sent before.
#[derive(Default)]
pub(super) struct Marks {
    pub(super) sent: u64,
    pub(super) collected: u64,
    pub(super) collected_at: Option<Instant>,
}

#[derive(Default)]
pub(super) struct FrameState {
    pub(super) backend: Backend,
    pub(super) frames: FrameNumbers,
    pub(super) times: FrameTimes,
    pub(super) marks: Marks,
    pub(super) held: Option<HeldFrame>,
    pub(super) draws_with_gpu: bool,
    pub(super) is_moving: bool,
    pub(super) is_touched: bool,
    pub(super) window: WindowState,
    pub(super) window_reader: WindowReader,
    pub(super) size: (u32, u32),
    pub(super) view_events: Vec<(u32, ViewEvent)>,
    pub(super) quit: bool,
    pub(super) is_gone: bool,
    pub(super) failure: Option<Error>,
    timelines: Timelines,
}

#[derive(Default)]
pub(super) enum WindowReader {
    #[default]
    None,
    Waiting(Box<dyn FnOnce() + Send>),
    Reading,
}

pub(super) enum HeldFrame {
    Driven,
    Observed(Instant),
    NativeViews,
}

#[derive(Default)]
pub(super) struct Shared {
    pub(super) screen: Mutex<Screen>,
    pub(super) content: Mutex<FrameContent>,
    pub(super) placements: Mutex<ViewPlacements>,
    pub(super) state: Mutex<FrameState>,
    pub(super) done: Condvar,
}

impl Shared {
    pub(super) fn wait_while(
        &self,
        mut orders: MutexGuard<'_, FrameState>,
        is_busy: impl Fn(&FrameState) -> bool,
    ) {
        while is_busy(&orders) && !orders.is_gone {
            orders = self
                .done
                .wait(orders)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    pub(super) fn heard(&self, refresh: &Refresh) {
        let numbered = refresh.deadlines.iter().flat_map(|known| known.timelines);
        let numbered = numbered.flatten().map(|known| Timeline {
            number: known.number,
            deadline: known.deadline,
        });
        if let Some(deadlines) = deadlines_of(refresh) {
            lock(&self.state).timelines.heard(deadlines, numbered);
        }
    }

    pub(super) fn show(&self) -> Result<(), aratu_vulkan::Error> {
        let timeline = {
            let orders = lock(&self.state);
            let is_free = orders.frames.on_shown.is_none();
            is_free.then(|| orders.timelines.number_at(Instant::now()))
        };
        lock(&self.screen).show_with(timeline.flatten(), RenderSurface::present)
    }

    pub(super) fn present_held(&self) {
        let mut screen = lock(&self.screen);
        let began = Instant::now();
        let timeline = {
            let mut orders = lock(&self.state);
            if orders.held.take().is_none() {
                return;
            }
            orders.timelines.number_at(began)
        };
        let shown = screen.show_with(timeline, RenderSurface::present_awaited);
        lock(&self.placements).apply();
        let mut orders = lock(&self.state);
        orders.times.presents_in = smoothed(orders.times.presents_in, began.elapsed());
        orders.failure = shown.err().map(Error::from).or(orders.failure.take());
        drop(orders);
        self.done.notify_all();
    }
}

pub(super) fn smoothed(before: Duration, took: Duration) -> Duration {
    let took = took.min(MAX_SAMPLE);
    match before {
        Duration::ZERO => took,
        before => (before * 3 + took) / 4,
    }
}

pub(super) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) struct PresentTrigger(pub(super) Arc<Shared>);

impl PresentTrigger {
    pub(crate) fn keyboard_moved(&self, refresh: Option<Instant>) {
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

// The compositor takes surfaces in the order that they come, and a frame of the GPU when it is ready.
pub(super) fn once_taken(is_of_gpu: bool, then: impl FnOnce() + Send + 'static) {
    if is_of_gpu {
        after_commit(then);
    } else {
        then();
    }
}

pub(super) fn notify_collected(shared: Arc<Shared>, sent: u64, times: usize) {
    after_commit(move || {
        if times > 1 {
            return notify_collected(shared, sent, times - 1);
        }
        let mut orders = lock(&shared.state);
        orders.marks.collected = orders.marks.collected.max(sent);
        orders.marks.collected_at = Some(Instant::now());
        drop(orders);
        shared.done.notify_all();
    });
}
