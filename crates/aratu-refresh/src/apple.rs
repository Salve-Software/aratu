//! `BGTaskScheduler`, and the loop of an app that has no screen yet. All of it is on the main thread. A task is
//! for one time, so each asks for the next one, and a simulator takes none.

use std::cell::RefCell;
use std::ptr::NonNull;
use std::time::{Duration, Instant};

use aratu_ui::{Task, is_open, turn_of_unseen, wake_unseen_by};
use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchTime};
use objc2::rc::{Allocated, Retained};
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use objc2_foundation::{NSArray, NSBundle, NSDate, NSError, NSString};

#[cfg(target_abi = "sim")]
use crate::simulator;
use crate::{Wake, aside, work};

#[link(name = "BackgroundTasks", kind = "framework")]
unsafe extern "C" {}

const INTERVAL: &str = "dev.aratu.refresh";

struct Running {
    task: Retained<AnyObject>,
    working: Option<Task>,
}

thread_local! {
    static RUNNING: RefCell<Option<Running>> = const { RefCell::new(None) };
}

fn name() -> Option<Retained<NSString>> {
    let app = NSBundle::mainBundle().bundleIdentifier()?;
    Some(NSString::from_str(&format!("{app}.refresh")))
}

fn scheduler() -> Retained<AnyObject> {
    // SAFETY: the class has this method, and its framework is linked.
    unsafe { msg_send![class!(BGTaskScheduler), sharedScheduler] }
}

// The system only takes this before the app has launched.
pub(crate) fn prepare() {
    let Some(name) = name().filter(|_| !cfg!(feature = "hosted")) else {
        return;
    };
    let begin = RcBlock::new(|task: NonNull<AnyObject>| {
        // SAFETY: the task lives during the call, and is kept here after it.
        let task = unsafe { Retained::retain(task.as_ptr()) };
        if let Some(task) = task {
            begin_task(task);
        }
    });
    // SAFETY: the scheduler copies the block, and calls it on the queue that it is given.
    let _is_known: bool = unsafe {
        msg_send![
            &*scheduler(),
            registerForTaskWithIdentifier: &*name,
            usingQueue: DispatchQueue::main(),
            launchHandler: &*begin
        ]
    };
    #[cfg(target_abi = "sim")]
    simulator::prepare();
}

pub(crate) fn begin(wake: Wake, done: impl FnOnce() + 'static) {
    go_on_without_a_screen();
    work::came(wake, |_| done());
}

fn begin_task(task: Retained<AnyObject>) {
    submit(kept_interval());
    let give_up = RcBlock::new(|| DispatchQueue::main().exec_async(|| end_task(false)));
    // SAFETY: the task has this property, and copies the block.
    let _: () = unsafe { msg_send![&*task, setExpirationHandler: &*give_up] };
    let working = None;
    RUNNING.set(Some(Running { task, working }));
    go_on_without_a_screen();
    let working = work::came(Wake::default(), end_task);
    RUNNING.with_borrow_mut(|running| {
        if let Some(running) = running {
            running.working = working;
        }
    });
}

fn end_task(is_done: bool) {
    if let Some(Running { task, working }) = RUNNING.take() {
        if let Some(working) = working {
            working.cancel();
        }
        // SAFETY: the task has this method, which is called once.
        let _: () = unsafe { msg_send![&*task, setTaskCompletedWithSuccess: is_done] };
    }
}

fn defaults() -> Retained<AnyObject> {
    // SAFETY: the class has this method.
    unsafe { msg_send![class!(NSUserDefaults), standardUserDefaults] }
}

fn kept_interval() -> Option<Duration> {
    let key = NSString::from_str(INTERVAL);
    // SAFETY: the defaults have this method, whose answer is 0 for what is not there.
    let seconds: f64 = unsafe { msg_send![&*defaults(), doubleForKey: &*key] };
    let interval = Duration::try_from_secs_f64(seconds).ok()?;
    (!interval.is_zero()).then_some(interval)
}

pub(crate) fn want(interval: Option<Duration>) {
    aside::want(interval, |wanted| match wanted {
        Some(interval) => refresh_every(interval),
        None => stop_refreshing(),
    });
}

fn refresh_every(interval: Duration) {
    if kept_interval() == Some(interval) {
        return submit_if_none_waits(interval);
    }
    let key = NSString::from_str(INTERVAL);
    // SAFETY: the defaults have this method.
    let _: () =
        unsafe { msg_send![&*defaults(), setDouble: interval.as_secs_f64(), forKey: &*key] };
    submit(Some(interval));
}

fn submit_if_none_waits(interval: Duration) {
    let on_answer = RcBlock::new(move |waiting: NonNull<NSArray<AnyObject>>| {
        // SAFETY: the array lives during the call.
        let waiting = unsafe { waiting.as_ref() };
        let own = name();
        let is_own = |request: Retained<AnyObject>| {
            // SAFETY: a request has this property.
            let name: Retained<NSString> = unsafe { msg_send![&*request, identifier] };
            own.as_ref() == Some(&name)
        };
        if !waiting.iter().any(is_own) {
            submit(Some(interval));
        }
    });
    // SAFETY: the scheduler has this method, and calls the block once, on a queue of its own.
    unsafe {
        let _: () =
            msg_send![&*scheduler(), getPendingTaskRequestsWithCompletionHandler: &*on_answer];
    }
}

fn stop_refreshing() {
    let key = NSString::from_str(INTERVAL);
    // SAFETY: the defaults and the scheduler have these methods.
    unsafe {
        let _: () = msg_send![&*defaults(), removeObjectForKey: &*key];
        if let Some(name) = name() {
            let _: () = msg_send![&*scheduler(), cancelTaskRequestWithIdentifier: &*name];
        }
    }
}

fn submit(interval: Option<Duration>) {
    let Some((name, interval)) = name().zip(interval) else {
        return;
    };
    let error: Option<&mut Option<Retained<NSError>>> = None;
    // SAFETY: the classes have these methods, and nobody has to be told of an error.
    let _is_taken: bool = unsafe {
        let request: Allocated<AnyObject> = msg_send![class!(BGAppRefreshTaskRequest), alloc];
        let request: Retained<AnyObject> = msg_send![request, initWithIdentifier: &*name];
        let begin = NSDate::dateWithTimeIntervalSinceNow(interval.as_secs_f64());
        let _: () = msg_send![&*request, setEarliestBeginDate: &*begin];
        msg_send![&*scheduler(), submitTaskRequest: &*request, error: error]
    };
}

fn go_on_without_a_screen() {
    if !is_open() {
        wake_unseen_by(|| DispatchQueue::main().exec_async(turn));
    }
}

// An app that has opened meanwhile goes on with the futures by itself.
fn turn() {
    let next = if is_open() { None } else { turn_of_unseen() };
    let Some(next) = next else {
        return;
    };
    let delay = next.saturating_duration_since(Instant::now());
    if let Ok(time) = DispatchTime::try_from(delay) {
        let _ = DispatchQueue::main().after(time, turn);
    }
}
