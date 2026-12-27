//! The refreshes of the display.

use std::cell::Cell;
use std::ffi::c_void;
use std::ptr::NonNull;
use std::rc::Rc;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

use ndk_sys::{AChoreographer, AChoreographerFrameCallbackData as FrameData};

use crate::system_functions::find_function;

const TIMELINES: usize = 3;
const CLOCK_SAMPLES: usize = 5;
const NANOS_PER_SECOND: i64 = 1_000_000_000;

/// A refresh of the display, which apps begin their frames with.
#[derive(Clone, Copy, Debug)]
pub struct Refresh {
    pub time: Instant,
    pub deadlines: Option<Deadlines>,
}

/// When the compositor collects frames: the next time, and every how long. They show `shown_after`
/// that. It has numbered the first ones.
#[derive(Clone, Copy, Debug)]
pub struct Deadlines {
    pub next: Instant,
    pub period: Duration,
    pub shown_after: Duration,
    pub timelines: [Option<Timeline>; TIMELINES],
}

/// One of the times when the compositor collects frames.
#[derive(Clone, Copy, Debug)]
pub struct Timeline {
    pub number: i64,
    pub deadline: Instant,
    pub shown: Instant,
}

type OnFrameData = unsafe extern "C" fn(*const FrameData, *mut c_void);
type Post = unsafe extern "C" fn(*mut AChoreographer, OnFrameData, *mut c_void);
type Time = unsafe extern "C" fn(*const FrameData) -> i64;
type Count = unsafe extern "C" fn(*const FrameData) -> usize;
type OfTimeline = unsafe extern "C" fn(*const FrameData, usize) -> i64;

// They came with Android 13.
#[derive(Clone, Copy)]
struct DeadlineFunctions {
    post: Post,
    time: Time,
    count: Count,
    deadline: OfTimeline,
    shown: OfTimeline,
    number: OfTimeline,
}

fn deadline_functions() -> Option<DeadlineFunctions> {
    static FUNCTIONS: LazyLock<Option<DeadlineFunctions>> = LazyLock::new(|| {
        let post = find_function(c"AChoreographer_postVsyncCallback")?;
        let time = find_function(c"AChoreographerFrameCallbackData_getFrameTimeNanos")?;
        let count = find_function(c"AChoreographerFrameCallbackData_getFrameTimelinesLength")?;
        let deadline =
            find_function(c"AChoreographerFrameCallbackData_getFrameTimelineDeadlineNanos")?;
        let shown = find_function(
            c"AChoreographerFrameCallbackData_getFrameTimelineExpectedPresentationTimeNanos",
        )?;
        let number = find_function(c"AChoreographerFrameCallbackData_getFrameTimelineVsyncId")?;
        // SAFETY: the NDK declares these functions with these signatures.
        unsafe {
            Some(DeadlineFunctions {
                post: std::mem::transmute::<*mut c_void, Post>(post.as_ptr()),
                time: std::mem::transmute::<*mut c_void, Time>(time.as_ptr()),
                count: std::mem::transmute::<*mut c_void, Count>(count.as_ptr()),
                deadline: std::mem::transmute::<*mut c_void, OfTimeline>(deadline.as_ptr()),
                shown: std::mem::transmute::<*mut c_void, OfTimeline>(shown.as_ptr()),
                number: std::mem::transmute::<*mut c_void, OfTimeline>(number.as_ptr()),
            })
        }
    });
    *FUNCTIONS
}

struct Vsync {
    is_requested: Cell<bool>,
    latest: Cell<Option<Refresh>>,
    then: Box<dyn Fn()>,
}

impl Vsync {
    fn arrived(&self, time: i64, deadlines: Option<Deadlines>) {
        self.is_requested.set(false);
        self.latest.set(Some(Refresh {
            time: instant(time),
            deadlines,
        }));
        (self.then)();
    }
}

/// The refreshes of the display, for a thread with a looper.
pub struct Choreographer {
    instance: NonNull<AChoreographer>,
    vsync: Rc<Vsync>,
}

impl Choreographer {
    /// Calls `then` with each refresh. Returns `None` if the thread has no looper.
    pub fn new(then: impl Fn() + 'static) -> Option<Self> {
        // SAFETY: it has no arguments, and returns null on a thread without a looper.
        let instance = unsafe { ndk_sys::AChoreographer_getInstance() };
        Some(Self {
            instance: NonNull::new(instance)?,
            vsync: Rc::new(Vsync {
                is_requested: Cell::new(false),
                latest: Cell::new(None),
                then: Box::new(then),
            }),
        })
    }

    /// Requests the next refresh, once until it arrives.
    pub fn request(&self) {
        if self.vsync.is_requested.replace(true) {
            return;
        }
        let instance = self.instance.as_ptr();
        let vsync = Rc::into_raw(Rc::clone(&self.vsync)).cast_mut().cast();
        // SAFETY: `Choreographer` is not `Send`, so this is the thread of the instance. The
        // callback runs there once, and takes the reference back.
        unsafe {
            match deadline_functions() {
                Some(functions) => (functions.post)(instance, on_frame_data, vsync),
                None => {
                    ndk_sys::AChoreographer_postFrameCallback64(instance, Some(on_time), vsync);
                }
            }
        }
    }

    /// Returns the refresh that arrived since the last call.
    pub fn take_refresh(&self) -> Option<Refresh> {
        self.vsync.latest.take()
    }
}

unsafe extern "C" fn on_time(nanos: i64, vsync: *mut c_void) {
    // SAFETY: `request` leaked this reference for this call alone.
    let vsync = unsafe { Rc::from_raw(vsync.cast::<Vsync>()) };
    vsync.arrived(nanos, None);
}

unsafe extern "C" fn on_frame_data(data: *const FrameData, vsync: *mut c_void) {
    // SAFETY: `request` leaked this reference for this call alone.
    let vsync = unsafe { Rc::from_raw(vsync.cast::<Vsync>()) };
    let Some(functions) = deadline_functions() else {
        return;
    };
    // SAFETY: the data is valid until this function returns, and the indices are below the count.
    let (time, timelines) = unsafe {
        let count = (functions.count)(data);
        let timeline = |index: usize| {
            (index < count).then(|| Timeline {
                number: (functions.number)(data, index),
                deadline: instant((functions.deadline)(data, index)),
                shown: instant((functions.shown)(data, index)),
            })
        };
        ((functions.time)(data), std::array::from_fn(timeline))
    };
    vsync.arrived(time, Deadlines::told_by(timelines));
}

impl Deadlines {
    fn told_by(timelines: [Option<Timeline>; TIMELINES]) -> Option<Self> {
        let [Some(first), Some(second), ..] = timelines else {
            return None;
        };
        let period = second.deadline.checked_duration_since(first.deadline)?;
        (!period.is_zero()).then_some(Self {
            next: first.deadline,
            period,
            shown_after: first.shown.saturating_duration_since(first.deadline),
            timelines,
        })
    }
}

fn monotonic_nanos() -> i64 {
    let mut now = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: the clock always exists, and `now` is valid for writes.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &raw mut now) };
    now.tv_sec * NANOS_PER_SECOND + now.tv_nsec
}

// `Instant` has no constructor from a clock value, so both clocks are read together once. The
// sample with the shortest reading is the one that nothing interrupted.
fn clock_origin() -> (Instant, i64) {
    static ORIGIN: LazyLock<(Instant, i64)> = LazyLock::new(|| {
        let sample = || {
            let instant = Instant::now();
            let nanos = monotonic_nanos();
            (instant.elapsed(), instant, nanos)
        };
        let samples = (1..CLOCK_SAMPLES).map(|_| sample());
        let (_, instant, nanos) = samples.fold(sample(), Ord::min);
        (instant, nanos)
    });
    *ORIGIN
}

/// Converts a time of `System.nanoTime`, as events have.
pub fn instant(monotonic_nanos: i64) -> Instant {
    let (origin, origin_nanos) = clock_origin();
    let offset = Duration::from_nanos((monotonic_nanos - origin_nanos).unsigned_abs());
    let instant = if monotonic_nanos >= origin_nanos {
        origin.checked_add(offset)
    } else {
        origin.checked_sub(offset)
    };
    instant.unwrap_or(origin)
}
