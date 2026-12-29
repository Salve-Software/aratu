//! What counts instructions: the system on a Mac, and on Linux Callgrind, which writes them down for a label
//! instead of telling them here. On a Mac also the cycles of frames that find nothing in the caches.

use std::ffi::CString;
use std::sync::atomic::AtomicBool;

#[cfg(target_os = "linux")]
use callgrind::Meter;
#[cfg(target_vendor = "apple")]
use usage::Meter;

pub(crate) static IS_COLD: AtomicBool = AtomicBool::new(false);

pub(crate) struct Count {
    label: CString,
    meter: Meter,
}

impl Count {
    pub(crate) fn of(label: &str) -> Self {
        Self {
            label: CString::new(label).expect("a label has no zero in it"),
            meter: Meter::begin(),
        }
    }

    pub(crate) fn frame(&mut self, work: impl FnOnce()) {
        self.meter.frame(work);
    }

    pub(crate) fn end(self) -> Option<u64> {
        self.meter.end(&self.label)
    }
}

#[cfg(not(any(target_vendor = "apple", target_os = "linux")))]
struct Meter;

#[cfg(not(any(target_vendor = "apple", target_os = "linux")))]
#[expect(clippy::unused_self, reason = "nothing counts here")]
impl Meter {
    fn begin() -> Self {
        Self
    }

    fn frame(&mut self, work: impl FnOnce()) {
        work();
    }

    fn end(self, _: &std::ffi::CStr) -> Option<u64> {
        None
    }
}

#[cfg(target_vendor = "apple")]
mod usage {
    use std::ffi::CStr;
    use std::hint::black_box;
    use std::sync::atomic::Ordering;

    use super::IS_COLD;

    const VERSION: i32 = 4;
    const INSTRUCTIONS: usize = 29;
    const CYCLES: usize = 30;
    // More than the caches of a processor of Apple have together.
    const ALL_THAT_CACHES_HOLD: usize = 64 << 20;
    const LINE: usize = 64;

    pub(super) enum Meter {
        Instructions { before: u64 },
        CyclesOfColdFrames { sum: u64, filling: Vec<u8> },
    }

    impl Meter {
        pub(super) fn begin() -> Self {
            if IS_COLD.load(Ordering::Relaxed) {
                let (sum, filling) = (0, vec![0; ALL_THAT_CACHES_HOLD]);
                return Self::CyclesOfColdFrames { sum, filling };
            }
            Self::Instructions {
                before: used(INSTRUCTIONS),
            }
        }

        pub(super) fn frame(&mut self, work: impl FnOnce()) {
            let Self::CyclesOfColdFrames { sum, filling } = self else {
                return work();
            };
            for byte in filling.iter_mut().step_by(LINE) {
                *byte = byte.wrapping_add(1);
            }
            black_box(filling);
            let before = used(CYCLES);
            work();
            *sum += used(CYCLES) - before;
        }

        #[expect(clippy::unnecessary_wraps, reason = "Callgrind tells nothing")]
        pub(super) fn end(self, _: &CStr) -> Option<u64> {
            Some(match self {
                Self::Instructions { before } => used(INSTRUCTIONS) - before,
                Self::CyclesOfColdFrames { sum, .. } => sum,
            })
        }
    }

    #[repr(C)]
    struct Usage {
        uuid: [u8; 16],
        fields: [u64; 40],
    }

    #[expect(unsafe_code, reason = "a call of the system that has no wrapper")]
    fn used(what: usize) -> u64 {
        unsafe extern "C" {
            fn proc_pid_rusage(pid: i32, version: i32, usage: *mut Usage) -> i32;
        }
        let mut usage = Usage {
            uuid: [0; 16],
            fields: [0; 40],
        };
        // SAFETY: `Usage` is as large as the structure of this version.
        let code = unsafe { proc_pid_rusage(std::process::id() as i32, VERSION, &raw mut usage) };
        assert_eq!(code, 0, "the system does not tell");
        usage.fields[what]
    }
}

#[cfg(target_os = "linux")]
mod callgrind {
    use std::ffi::CStr;

    const CALLGRIND: usize = (b'C' as usize) << 24 | (b'T' as usize) << 16;
    const ZERO: usize = CALLGRIND + 1;
    const DUMP_AT: usize = CALLGRIND + 3;

    pub(super) struct Meter;

    impl Meter {
        pub(super) fn begin() -> Self {
            request(ZERO, 0);
            Self
        }

        #[expect(clippy::unused_self, reason = "Callgrind counts all that runs")]
        pub(super) fn frame(&mut self, work: impl FnOnce()) {
            work();
        }

        #[expect(clippy::unused_self, reason = "there is one Callgrind")]
        pub(super) fn end(self, label: &CStr) -> Option<u64> {
            request(DUMP_AT, label.as_ptr() as usize);
            None
        }
    }

    // Rotations that add up to nothing, which Valgrind takes for a request, as `valgrind.h` has them.
    #[expect(unsafe_code, reason = "a request is a sequence of instructions")]
    fn request(kind: usize, argument: usize) {
        let arguments = [kind, argument, 0, 0, 0, 0];
        #[cfg(target_arch = "x86_64")]
        // SAFETY: without Valgrind nothing changes but `rdx`, and with it the arguments are read.
        unsafe {
            std::arch::asm!(
                "rol rdi, 3",
                "rol rdi, 13",
                "rol rdi, 61",
                "rol rdi, 51",
                "xchg rbx, rbx",
                in("rax") arguments.as_ptr(),
                inout("rdx") 0_usize => _,
            );
        }
        #[cfg(target_arch = "aarch64")]
        // SAFETY: without Valgrind nothing changes but `x3`, and with it the arguments are read.
        unsafe {
            std::arch::asm!(
                "ror x12, x12, #3",
                "ror x12, x12, #13",
                "ror x12, x12, #51",
                "ror x12, x12, #61",
                "orr x10, x10, x10",
                in("x4") arguments.as_ptr(),
                inout("x3") 0_usize => _,
            );
        }
    }
}
