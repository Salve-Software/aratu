//! The turns of an app. A looper of Android gives it one whenever something came for it.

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
use jni::strings::JNIStr;
use jni::sys::{JNI_VERSION_1_6, JNIEnv, jboolean};
use jni::{Env, JavaVM, jni_sig, jni_str};
use ndk::looper::{ForeignLooper, ThreadLooper};

use crate::events::{ActivityEvent, Event};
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
        for (descriptor, on_call) in self.descriptors() {
            // SAFETY: the callbacks take no data, and the looper forgets the descriptors before
            // they close, when the seat is dropped.
            unsafe {
                ndk_sys::ALooper_addFd(looper, descriptor, kind, readable, on_call, ptr::null_mut())
            };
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

pub(crate) fn is_running() -> bool {
    SEAT.with_borrow(Option::is_some)
}

pub(crate) fn is_of_this_thread(inbox: &Inbox) -> bool {
    SEAT.with_borrow(|seat| {
        seat.as_ref()
            .is_some_and(|seat| std::ptr::eq(&raw const *seat.inbox, inbox))
    })
}

pub(crate) fn take_turn(env: &mut Env) -> jni::errors::Result<()> {
    let Some(seat) = seat() else { return Ok(()) };
    let Some(mut guest) = seat.guest_between_turns.take() else {
        seat.inbox.bell.ring();
        return Ok(());
    };
    match guest.take_turn() {
        NextTurn::At(time) => seat.alarm.set(Some(time)),
        NextTurn::WhenCalled => seat.alarm.set(None),
        NextTurn::Never => {
            SEAT.take();
            guest.end();
            return if seat.inbox.is_on_main_thread {
                seat.inbox.app_ended(env)
            } else {
                quit_looper(env)
            };
        }
    }
    seat.guest_between_turns.set(Some(guest));
    Ok(())
}

// The main thread has room for one app, and an activity comes while the last one goes.
pub(crate) fn replace_app() {
    let Some(seat) = SEAT.take() else { return };
    if let Some(mut guest) = seat.guest_between_turns.take() {
        seat.inbox.await_state();
        for event in [ActivityEvent::Stopped, ActivityEvent::StateNeeded] {
            seat.inbox.add(Event::Activity(event));
        }
        guest.take_turn();
        guest.end();
    }
    seat.inbox.app_was_replaced();
}

fn quit_looper(env: &mut Env) -> jni::errors::Result<()> {
    let class = jni_str!("android/os/Looper");
    let own = jni_sig!("()Landroid/os/Looper;");
    let looper = env.call_static_method(class, jni_str!("myLooper"), own, &[])?;
    env.call_method(looper.l()?, jni_str!("quit"), jni_sig!("()V"), &[])?;
    Ok(())
}

pub(crate) fn run(inbox: Arc<Inbox>, guest: Box<dyn Guest>) -> io::Result<()> {
    let looper = ThreadLooper::for_thread().ok_or(io::ErrorKind::Unsupported)?;
    let is_on_main_thread = inbox.is_on_main_thread;
    let seat = Seat {
        guest_between_turns: Cell::new(Some(guest)),
        inbox,
        alarm: Alarm::new()?,
        looper: looper.into_foreign(),
    };
    seat.listen();
    SEAT.set(Some(Rc::new(seat)));
    give_turn();
    if !is_on_main_thread {
        if let Some(method) = RUN_LOOPER.get() {
            method.call();
        }
        SEAT.take();
    }
    Ok(())
}
