//! The turns of an app. A looper of Android gives it one whenever something came for it.

#[cfg_attr(feature = "hosted", path = "turns/several.rs")]
#[cfg_attr(not(feature = "hosted"), path = "turns/alone.rs")]
pub(crate) mod seats;

use std::cell::{Cell, RefCell};
use std::ffi::{c_int, c_void};
use std::io;
use std::ptr;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use jni::ids::JStaticMethodID;
use jni::objects::JClass;
use jni::refs::Global;
use jni::signature::MethodSignature;
use jni::strings::JNIStr;
use jni::sys::{JNI_VERSION_1_6, JNIEnv, jboolean, jlong, jvalue};
use jni::{Env, JavaVM, jni_sig, jni_str};
use ndk::looper::{ForeignLooper, ThreadLooper};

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

    /// Called as the turns of the app begin, and as they end before those of another one.
    #[cfg(feature = "hosted")]
    fn set_current(&mut self, is_current: bool);

    /// Called after the last turn.
    fn end(self: Box<Self>);
}

struct Seat {
    guest_between_turns: Cell<Option<Box<dyn Guest>>>,
    inbox: Arc<Inbox>,
    alarm: Alarm,
    looper: ForeignLooper,
}

impl Seat {
    fn descriptors(&self) -> [(c_int, ndk_sys::ALooper_callbackFunc); 2] {
        [
            (self.inbox.bell.descriptor(), Some(on_bell)),
            (self.alarm.descriptor(), Some(on_alarm)),
        ]
    }

    fn listen(&self) {
        let looper = self.looper.ptr().as_ptr();
        let kind = ndk_sys::ALOOPER_POLL_CALLBACK;
        let readable = ndk_sys::ALOOPER_EVENT_INPUT as c_int;
        let app = ptr::without_provenance_mut(self.inbox.number as usize);
        for (descriptor, on_call) in self.descriptors() {
            // SAFETY: the callbacks take a number, and the looper forgets the descriptors before they
            // close, when the seat is dropped.
            unsafe { ndk_sys::ALooper_addFd(looper, descriptor, kind, readable, on_call, app) };
        }
    }
}

impl Drop for Seat {
    fn drop(&mut self) {
        for (descriptor, _) in self.descriptors() {
            // SAFETY: the looper and the descriptors are alive.
            unsafe { ndk_sys::ALooper_removeFd(self.looper.ptr().as_ptr(), descriptor) };
        }
    }
}

thread_local! {
    static SEATS: RefCell<Vec<Rc<Seat>>> = const { RefCell::new(Vec::new()) };
}

fn seat_of(app: jlong) -> Option<Rc<Seat>> {
    let is_of_app = |seat: &&Rc<Seat>| seat.inbox.number == app;
    SEATS.with_borrow(|seats| seats.iter().find(is_of_app).cloned())
}

pub(crate) fn is_of_this_thread(inbox: &Inbox) -> bool {
    seat_of(inbox.number).is_some()
}

pub(crate) fn is_any_in_sight() -> bool {
    SEATS.with_borrow(|seats| seats.iter().any(|seat| seat.inbox.is_in_sight()))
}

struct StaticMethod {
    class: Global<JClass<'static>>,
    id: JStaticMethodID,
}

impl StaticMethod {
    fn new(
        env: &mut Env,
        class: &JClass,
        name: &JNIStr,
        signature: MethodSignature,
    ) -> jni::errors::Result<Self> {
        Ok(Self {
            id: env.get_static_method_id(class, name, signature)?,
            class: env.new_global_ref(class)?,
        })
    }

    // What Java throws goes on to the Java code beneath.
    fn call(&self, arguments: &[jvalue]) {
        let Some(env) = raw_env() else { return };
        // SAFETY: the environment is that of this thread, and the arguments are those of the method.
        unsafe {
            let functions = (**env).v1_4;
            if (functions.ExceptionCheck)(env) as jboolean == jni::sys::JNI_FALSE {
                let (class, method) = (self.class.as_raw(), self.id.into_raw());
                (functions.CallStaticVoidMethodA)(env, class, method, arguments.as_ptr());
            }
        }
    }
}

pub(crate) fn raw_env() -> Option<*mut JNIEnv> {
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
        let turn = StaticMethod::new(env, native, jni_str!("turn"), jni_sig!("(J)V"))?;
        let looper = env.find_class(jni_str!("android/os/Looper"))?;
        let run = StaticMethod::new(env, &looper, jni_str!("loop"), jni_sig!("()V"))?;
        let _ = (GIVE_TURN.set(turn), RUN_LOOPER.set(run));
    }
    Ok(())
}

pub(crate) fn give_turn(app: jlong) {
    if let Some(method) = GIVE_TURN.get() {
        method.call(&[jvalue { j: app }]);
    }
}

fn number_in(data: *mut c_void) -> jlong {
    data.addr() as jlong
}

unsafe extern "C" fn on_bell(_: c_int, _: c_int, data: *mut c_void) -> c_int {
    let app = number_in(data);
    if let Some(seat) = seat_of(app) {
        seat.inbox.bell.silence();
        give_turn(app);
    }
    1
}

unsafe extern "C" fn on_alarm(_: c_int, _: c_int, data: *mut c_void) -> c_int {
    let app = number_in(data);
    if let Some(seat) = seat_of(app) {
        seat.alarm.silence();
        give_turn(app);
    }
    1
}

pub(crate) fn take_turn(env: &mut Env, app: jlong) -> jni::errors::Result<()> {
    let Some(seat) = seat_of(app) else {
        return Ok(());
    };
    let Some(mut guest) = seats::begin_turn(&seat) else {
        seat.inbox.bell.ring();
        return Ok(());
    };
    match guest.take_turn() {
        NextTurn::At(time) => seat.alarm.set(Some(time)),
        NextTurn::WhenCalled => seat.alarm.set(None),
        NextTurn::Never => {
            SEATS.with_borrow_mut(|seats| seats.retain(|other| !Rc::ptr_eq(other, &seat)));
            guest.end();
            return seats::app_ended(env, &seat);
        }
    }
    seat.guest_between_turns.set(Some(guest));
    Ok(())
}

pub(crate) fn run(inbox: Arc<Inbox>, guest: Box<dyn Guest>) -> io::Result<()> {
    let looper = ThreadLooper::for_thread().ok_or(io::ErrorKind::Unsupported)?;
    let app = inbox.number;
    let has_own_thread = seats::has_own_thread(&inbox);
    let seat = Rc::new(Seat {
        guest_between_turns: Cell::new(Some(guest)),
        inbox,
        alarm: Alarm::new()?,
        looper: looper.into_foreign(),
    });
    seat.listen();
    seats::take(&seat);
    SEATS.with_borrow_mut(|seats| seats.push(seat));
    give_turn(app);
    if has_own_thread {
        if let Some(method) = RUN_LOOPER.get() {
            method.call(&[]);
        }
        SEATS.take();
    }
    Ok(())
}
