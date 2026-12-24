//! The memory of the process.

use core::ffi::c_int;

const PURGE: c_int = -101;
const PURGE_ALL: c_int = -104;

unsafe extern "C" {
    fn mallopt(option: c_int, value: c_int) -> c_int;
}

/// Gives the system back what the allocator keeps for later.
pub fn release_unused_memory() {
    // SAFETY: it only takes numbers, and refuses an option that this Android does not have.
    unsafe {
        if mallopt(PURGE_ALL, 0) == 0 {
            mallopt(PURGE, 0);
        }
    }
}
