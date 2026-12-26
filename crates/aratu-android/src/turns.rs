//! The turns of an app. A looper of Android gives it one whenever something came for it.

use std::cell::RefCell;
use std::ffi::{c_int, c_void};
use std::ptr;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use jni::ids::JStaticMethodID;
use jni::objects::JClass;
use jni::refs::Global;
use jni::strings::JNIStr;
use jni::sys::{JNI_VERSION_1_6, JNIEnv, jboolean};
use jni::{Env, JavaVM, jni_sig, jni_str};
use ndk::looper::ThreadLooper;

use crate::inbox::Inbox;
use crate::wakes::Alarm;

/// When an app gets its next turn, if nothing comes for it before.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NextTurn {
    At(Instant),
    WhenCalled,
    /// Never: the app has ended.
    Never,
}

/// An app that a looper gives turns.
pub trait Guest {
    fn take_turn(&mut self) -> NextTurn;
}

struct Seat {
    guest: Rc<RefCell<dyn Guest>>,
    inbox: Arc<Inbox>,
    alarm: Alarm,
}

thread_local! {
    static SEAT: RefCell<Option<Rc<Seat>>> = const { RefCell::new(None) };
}

struct StaticMethod {
    class: Global<JClass<'static>>,
    id: JStaticMethodID,
}

impl StaticMethod {
    fn new(env: &mut Env, class: &JClass, name: &JNIStr) -> jni::errors::Result<Self> {
        Ok(Self {
            id: env.get_static_method_id(class, name, jni_sig!("()V"))?,
            class: env.new_global_ref(class)?,
        })
    }

    // What Java throws goes on to the Java code beneath.
    fn call(&self) {
        let Some(env) = raw_env() else { return };
        // SAFETY: the environment is that of this thread, and the method takes nothing.
        unsafe {
            let functions = (**env).v1_4;
            if (functions.ExceptionCheck)(env) as jboolean == jni::sys::JNI_FALSE {
                let class = self.class.as_raw();
                (functions.CallStaticVoidMethodA)(env, class, self.id.into_raw(), ptr::null());
            }
        }
    }
}

fn raw_env() -> Option<*mut JNIEnv> {
    let vm = JavaVM::singleton().ok()?.get_raw();
    let mut env: *mut c_void = ptr::null_mut();
    // SAFETY: the virtual machine never ends before the process.
    let found = unsafe { ((**vm).v1_4.GetEnv)(vm, &raw mut env, JNI_VERSION_1_6) };
    (found == jni::sys::JNI_OK).then_some(env.cast())
}

static GIVE_TURN: OnceLock<StaticMethod> = OnceLock::new();
static RUN_LOOPER: OnceLock<StaticMethod> = OnceLock::new();

pub(crate) fn find_methods(env: &mut Env, native: &JClass) -> jni::errors::Result<()> {
    if GIVE_TURN.get().is_none() {
        let turn = StaticMethod::new(env, native, jni_str!("turn"))?;
        let looper = env.find_class(jni_str!("android/os/Looper"))?;
        let run = StaticMethod::new(env, &looper, jni_str!("loop"))?;
        let _ = (GIVE_TURN.set(turn), RUN_LOOPER.set(run));
    }
    Ok(())
}

/// Gives the app of this thread a turn. A callback of its looper calls it.
pub fn give_turn() {
    if let Some(method) = GIVE_TURN.get() {
        method.call();
    }
}

fn seat() -> Option<Rc<Seat>> {
    SEAT.with_borrow(Clone::clone)
}

unsafe extern "C" fn on_bell(_: c_int, _: c_int, _: *mut c_void) -> c_int {
    if let Some(seat) = seat() {
        seat.inbox.bell.silence();
        give_turn();
    }
    1
}

unsafe extern "C" fn on_alarm(_: c_int, _: c_int, _: *mut c_void) -> c_int {
    if let Some(seat) = seat() {
        seat.alarm.silence();
        give_turn();
    }
    1
}

pub(crate) fn take_turn(env: &mut Env) -> jni::errors::Result<()> {
    let Some(seat) = seat() else { return Ok(()) };
    let Ok(mut guest) = seat.guest.try_borrow_mut() else {
        seat.inbox.bell.ring();
        return Ok(());
    };
    let next = guest.take_turn();
    drop(guest);
    match next {
        NextTurn::At(time) => seat.alarm.set(Some(time)),
        NextTurn::WhenCalled => seat.alarm.set(None),
        NextTurn::Never => {
            SEAT.take();
            quit_looper(env)?;
        }
    }
    Ok(())
}

fn quit_looper(env: &mut Env) -> jni::errors::Result<()> {
    let class = jni_str!("android/os/Looper");
    let own = jni_sig!("()Landroid/os/Looper;");
    let looper = env.call_static_method(class, jni_str!("myLooper"), own, &[])?;
    env.call_method(looper.l()?, jni_str!("quit"), jni_sig!("()V"), &[])?;
    Ok(())
}

pub(crate) fn run<G: Guest + 'static>(inbox: Arc<Inbox>, guest: G) -> std::io::Result<G> {
    let looper = ThreadLooper::for_thread().ok_or(std::io::ErrorKind::Unsupported)?;
    let looper = looper.as_foreign().ptr().as_ptr();
    let guest = Rc::new(RefCell::new(guest));
    let seat = Rc::new(Seat {
        guest: guest.clone(),
        inbox,
        alarm: Alarm::new()?,
    });
    SEAT.set(Some(seat.clone()));
    let calls: [(c_int, ndk_sys::ALooper_callbackFunc); 2] = [
        (seat.inbox.bell.descriptor(), Some(on_bell)),
        (seat.alarm.descriptor(), Some(on_alarm)),
    ];
    let kind = ndk_sys::ALOOPER_POLL_CALLBACK;
    let readable = ndk_sys::ALOOPER_EVENT_INPUT as c_int;
    for (descriptor, callback) in calls {
        // SAFETY: the looper is that of this thread. It forgets the descriptors below, while they
        // are open, and the callbacks take no data.
        unsafe {
            ndk_sys::ALooper_addFd(
                looper,
                descriptor,
                kind,
                readable,
                callback,
                ptr::null_mut(),
            )
        };
    }
    give_turn();
    if let Some(method) = RUN_LOOPER.get() {
        method.call();
    }
    for (descriptor, _) in calls {
        // SAFETY: as above.
        unsafe { ndk_sys::ALooper_removeFd(looper, descriptor) };
    }
    SEAT.take();
    drop(seat);
    let guest = Rc::try_unwrap(guest).map_err(|_| std::io::ErrorKind::ResourceBusy)?;
    Ok(guest.into_inner())
}
