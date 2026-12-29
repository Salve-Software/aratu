//! What counts instructions: the system on a Mac, and on Linux Callgrind, which writes them down for a label
//! instead of telling them here.

#[cfg(target_vendor = "apple")]
#[expect(clippy::unnecessary_wraps, reason = "Callgrind tells nothing")]
pub(crate) fn counted(_: &str, work: impl FnOnce()) -> Option<u64> {
    let before = usage::instructions();
    work();
    Some(usage::instructions() - before)
}

#[cfg(target_os = "linux")]
pub(crate) fn counted(label: &str, work: impl FnOnce()) -> Option<u64> {
    let label = std::ffi::CString::new(label).expect("a label has no zero in it");
    callgrind::zero();
    work();
    callgrind::dump_as(&label);
    None
}

#[cfg(not(any(target_vendor = "apple", target_os = "linux")))]
pub(crate) fn counted(_: &str, work: impl FnOnce()) -> Option<u64> {
    work();
    None
}

#[cfg(target_vendor = "apple")]
mod usage {
    #[repr(C)]
    struct Usage {
        uuid: [u8; 16],
        fields: [u64; 40],
    }

    const VERSION: i32 = 4;
    const INSTRUCTIONS: usize = 29;

    #[expect(unsafe_code, reason = "a call of the system that has no wrapper")]
    pub(super) fn instructions() -> u64 {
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
        usage.fields[INSTRUCTIONS]
    }
}

#[cfg(target_os = "linux")]
mod callgrind {
    use std::ffi::CStr;

    const CALLGRIND: usize = (b'C' as usize) << 24 | (b'T' as usize) << 16;
    const ZERO: usize = CALLGRIND + 1;
    const DUMP_AT: usize = CALLGRIND + 3;

    pub(super) fn zero() {
        request(ZERO, 0);
    }

    pub(super) fn dump_as(label: &CStr) {
        request(DUMP_AT, label.as_ptr() as usize);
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
