use std::cell::Cell;
use std::ffi::c_void;
use std::ptr::NonNull;
use std::rc::Rc;
use std::sync::LazyLock;
use std::time::{Duration, Instant};

const CLOCK_SAMPLES: usize = 5;
const NANOS_PER_SECOND: i64 = 1_000_000_000;

#[derive(Default)]
struct Vsync {
    is_requested: Cell<bool>,
    latest: Cell<Option<Instant>>,
}

/// The vsync of the display, for a thread that polls its looper.
pub struct Choreographer {
    instance: NonNull<ndk_sys::AChoreographer>,
    vsync: Rc<Vsync>,
}

impl Choreographer {
    /// Returns `None` if the thread has no looper.
    pub fn new() -> Option<Self> {
        // SAFETY: it has no arguments, and returns null on a thread without a looper.
        let instance = unsafe { ndk_sys::AChoreographer_getInstance() };
        Some(Self {
            instance: NonNull::new(instance)?,
            vsync: Rc::default(),
        })
    }

    /// Requests the next vsync, once until it arrives.
    pub fn request(&self) {
        if self.vsync.is_requested.replace(true) {
            return;
        }
        let vsync = Rc::into_raw(Rc::clone(&self.vsync)).cast_mut().cast();
        // SAFETY: `Choreographer` is not `Send`, so this is the thread of the instance.
        // `on_vsync` runs there once, and takes the reference back.
        unsafe {
            ndk_sys::AChoreographer_postFrameCallback64(
                self.instance.as_ptr(),
                Some(on_vsync),
                vsync,
            );
        }
    }

    /// Returns the time of the vsync that arrived since the last call.
    pub fn take_vsync(&self) -> Option<Instant> {
        self.vsync.latest.take()
    }
}

unsafe extern "C" fn on_vsync(nanos: i64, vsync: *mut c_void) {
    // SAFETY: `request` leaked this reference for this call alone.
    let vsync = unsafe { Rc::from_raw(vsync.cast::<Vsync>()) };
    vsync.is_requested.set(false);
    vsync.latest.set(Some(instant(nanos)));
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
