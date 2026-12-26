//! What wakes a looper: a bell that any thread rings, and an alarm for a time.

use std::cell::Cell;
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};
use std::ptr;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const SHORTEST_WAIT: Duration = Duration::from_nanos(1);

fn owned(descriptor: RawFd) -> io::Result<File> {
    if descriptor < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: the system just made this descriptor, and nobody else has it.
    Ok(unsafe { OwnedFd::from_raw_fd(descriptor) }.into())
}

// Both kinds of descriptors hold a count of 8 bytes, which a read takes away.
fn take_count(mut descriptor: &File) {
    let _ = descriptor.read(&mut [0; 8]);
}

pub(crate) struct Bell {
    descriptor: File,
    is_rung: AtomicBool,
}

impl Bell {
    pub(crate) fn new() -> io::Result<Self> {
        // SAFETY: it only takes numbers.
        let descriptor = unsafe { libc::eventfd(0, libc::EFD_NONBLOCK | libc::EFD_CLOEXEC) };
        Ok(Self {
            descriptor: owned(descriptor)?,
            is_rung: AtomicBool::new(false),
        })
    }

    pub(crate) fn ring(&self) {
        if !self.is_rung.swap(true, Ordering::AcqRel) {
            let _ = (&self.descriptor).write(&1_u64.to_ne_bytes());
        }
    }

    // What was told before a ring is seen by whoever answers it after this.
    pub(crate) fn silence(&self) {
        take_count(&self.descriptor);
        self.is_rung.swap(false, Ordering::AcqRel);
    }

    pub(crate) fn descriptor(&self) -> RawFd {
        self.descriptor.as_raw_fd()
    }
}

pub(crate) struct Alarm {
    descriptor: File,
    set_for: Cell<Option<Instant>>,
}

impl Alarm {
    pub(crate) fn new() -> io::Result<Self> {
        let flags = libc::TFD_NONBLOCK | libc::TFD_CLOEXEC;
        // SAFETY: it only takes numbers.
        let descriptor = unsafe { libc::timerfd_create(libc::CLOCK_MONOTONIC, flags) };
        Ok(Self {
            descriptor: owned(descriptor)?,
            set_for: Cell::new(None),
        })
    }

    pub(crate) fn set(&self, time: Option<Instant>) {
        if self.set_for.replace(time) == time {
            return;
        }
        let wait = time.map(|time| time.saturating_duration_since(Instant::now()));
        let wait = wait.map_or(Duration::ZERO, |wait| wait.max(SHORTEST_WAIT));
        let once = libc::timespec {
            tv_sec: 0,
            tv_nsec: 0,
        };
        let timer = libc::itimerspec {
            it_interval: once,
            it_value: libc::timespec {
                tv_sec: wait.as_secs() as libc::time_t,
                tv_nsec: wait.subsec_nanos().into(),
            },
        };
        // SAFETY: the timer is valid for the call, which does not ask for the one of before.
        unsafe {
            libc::timerfd_settime(
                self.descriptor.as_raw_fd(),
                0,
                &raw const timer,
                ptr::null_mut(),
            )
        };
    }

    pub(crate) fn silence(&self) {
        take_count(&self.descriptor);
        self.set_for.set(None);
    }

    pub(crate) fn descriptor(&self) -> RawFd {
        self.descriptor.as_raw_fd()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_ready(descriptor: RawFd, millis: i32) -> bool {
        let mut polled = libc::pollfd {
            fd: descriptor,
            events: libc::POLLIN,
            revents: 0,
        };
        // SAFETY: there is one valid entry.
        unsafe { libc::poll(&raw mut polled, 1, millis) == 1 }
    }

    #[test]
    fn a_bell_rings_until_it_is_silenced() {
        let bell = Bell::new().unwrap();
        assert!(!is_ready(bell.descriptor(), 0));
        for _ in 0..2 {
            bell.ring();
            bell.ring();
            assert!(is_ready(bell.descriptor(), 0));
            bell.silence();
            assert!(!is_ready(bell.descriptor(), 0));
        }
    }

    #[test]
    fn an_alarm_rings_at_its_time_and_once() {
        let alarm = Alarm::new().unwrap();
        let start = Instant::now();
        alarm.set(Some(start + Duration::from_millis(20)));
        assert!(!is_ready(alarm.descriptor(), 0));
        assert!(is_ready(alarm.descriptor(), 1000));
        assert!(start.elapsed() >= Duration::from_millis(20));
        alarm.silence();
        assert!(!is_ready(alarm.descriptor(), 40));
    }

    #[test]
    fn an_alarm_for_a_time_that_passed_rings_at_once() {
        let alarm = Alarm::new().unwrap();
        alarm.set(Some(Instant::now()));
        assert!(is_ready(alarm.descriptor(), 1000));
    }

    #[test]
    fn an_alarm_that_is_taken_back_does_not_ring() {
        let alarm = Alarm::new().unwrap();
        alarm.set(Some(Instant::now() + Duration::from_millis(10)));
        alarm.set(None);
        assert!(!is_ready(alarm.descriptor(), 40));
    }
}
