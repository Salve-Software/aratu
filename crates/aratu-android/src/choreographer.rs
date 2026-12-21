use std::cell::Cell;
use std::ffi::c_void;
use std::ptr::NonNull;
use std::rc::Rc;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

/// How often both clocks are read, to go by the time nothing came in between.
const READINGS: usize = 5;

/// Whether a tick was asked for, and the refresh of the one that came since the last look.
#[derive(Default)]
struct Ticks {
    asked: Cell<bool>,
    came: Cell<Option<Instant>>,
}

/// The display's vsync, for the thread that made it while it polls its looper.
pub struct Choreographer {
    instance: NonNull<ndk_sys::AChoreographer>,
    ticks: Rc<Ticks>,
}

impl Choreographer {
    /// `None` on a thread with no looper.
    pub fn new() -> Option<Self> {
        // SAFETY: it takes nothing and returns null on a thread with no looper.
        let instance = unsafe { ndk_sys::AChoreographer_getInstance() };
        Some(Self {
            instance: NonNull::new(instance)?,
            ticks: Rc::default(),
        })
    }

    /// Asks for the next vsync, once however many times it is called before that.
    pub fn request(&self) {
        if self.ticks.asked.replace(true) {
            return;
        }
        let ticks = Rc::into_raw(Rc::clone(&self.ticks)).cast_mut().cast();
        // SAFETY: the instance belongs to this thread, as `Choreographer` is not `Send`. The
        // callback runs once, on this thread, and takes back the reference passed to it.
        unsafe {
            ndk_sys::AChoreographer_postFrameCallback64(self.instance.as_ptr(), Some(tick), ticks);
        }
    }

    /// When the refresh began that was asked for and came since the last call.
    pub fn take_tick(&self) -> Option<Instant> {
        self.ticks.came.take()
    }
}

/// Nanoseconds of the monotonic clock, in which the system tells times.
fn monotonic() -> i64 {
    let mut now = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    // SAFETY: the clock exists, and `now` is there to be written.
    unsafe { libc::clock_gettime(libc::CLOCK_MONOTONIC, &mut now) };
    now.tv_sec * 1_000_000_000 + now.tv_nsec
}

/// An instant told by the system, by one that was read on both clocks at once.
pub(crate) fn instant(nanos: i64) -> Instant {
    static BOTH: LazyLock<(Instant, i64)> = LazyLock::new(|| {
        let read = || {
            let (then, told) = (Instant::now(), monotonic());
            (then.elapsed(), then, told)
        };
        let (_, then, told) = (1..READINGS).fold(read(), |best, _| best.min(read()));
        (then, told)
    });
    let (then, told) = *BOTH;
    let apart = Duration::from_nanos((nanos - told).unsigned_abs());
    let instant = match nanos >= told {
        true => then.checked_add(apart),
        false => then.checked_sub(apart),
    };
    instant.unwrap_or(then)
}

unsafe extern "C" fn tick(refresh: i64, ticks: *mut c_void) {
    // SAFETY: `request` passed a reference of its own, which only this call takes back.
    let ticks = unsafe { Rc::from_raw(ticks.cast::<Ticks>()) };
    ticks.asked.set(false);
    ticks.came.set(Some(instant(refresh)));
}
