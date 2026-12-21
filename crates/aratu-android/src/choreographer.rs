use std::cell::Cell;
use std::ffi::c_void;
use std::ptr::NonNull;
use std::rc::Rc;

/// Whether a tick was asked for and whether one came since the last look.
#[derive(Default)]
struct Ticks {
    asked: Cell<bool>,
    came: Cell<bool>,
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

    /// Whether a vsync that was asked for came since the last call.
    pub fn take_tick(&self) -> bool {
        self.ticks.came.take()
    }
}

unsafe extern "C" fn tick(_: i64, ticks: *mut c_void) {
    // SAFETY: `request` passed a reference of its own, which only this call takes back.
    let ticks = unsafe { Rc::from_raw(ticks.cast::<Ticks>()) };
    ticks.asked.set(false);
    ticks.came.set(true);
}
