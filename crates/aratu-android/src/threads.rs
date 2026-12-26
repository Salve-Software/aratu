//! How the system shares the processors between the threads.

use core::ffi::c_int;

/// What a thread is for, which says how soon it runs when there are more than processors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThreadRole {
    /// As the main thread of the app in front, and the one that draws its views.
    Draws,
    /// As the threads that help to draw views.
    DrawsAhead,
    Works,
}

impl ThreadRole {
    fn niceness(self) -> c_int {
        match self {
            Self::Draws => -10,
            Self::DrawsAhead => -2,
            Self::Works => 0,
        }
    }

    /// Gives the role to the current thread, and to those that it starts from now on.
    pub fn take(self) {
        // SAFETY: it only takes numbers, and 0 is the current thread.
        unsafe { libc::setpriority(libc::PRIO_PROCESS, 0, self.niceness()) };
    }
}

/// Lets the threads that the current one starts from now on work, and not draw as it does.
pub fn start_only_threads_that_work() {
    let param = libc::sched_param { sched_priority: 0 };
    // SAFETY: 0 is the current thread, and `param` lives through the call.
    unsafe {
        if libc::sched_getscheduler(0) == libc::SCHED_NORMAL {
            let policy = libc::SCHED_NORMAL | libc::SCHED_RESET_ON_FORK;
            libc::sched_setscheduler(0, policy, &raw const param);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::thread;

    use super::*;

    fn niceness() -> c_int {
        // SAFETY: it only takes numbers, and 0 is the current thread.
        unsafe { libc::getpriority(libc::PRIO_PROCESS, 0) }
    }

    fn niceness_of_a_new_thread() -> c_int {
        thread::spawn(niceness).join().unwrap()
    }

    #[test]
    fn a_thread_that_draws_may_start_threads_that_do_not() {
        let drawing = thread::spawn(|| {
            ThreadRole::Draws.take();
            assert_eq!(niceness(), -10);
            assert_eq!(niceness_of_a_new_thread(), -10);

            start_only_threads_that_work();
            assert_eq!(niceness(), -10);
            assert_eq!(niceness_of_a_new_thread(), 0);
        });
        drawing.join().unwrap();
    }
}
