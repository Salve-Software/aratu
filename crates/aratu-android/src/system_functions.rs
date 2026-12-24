//! Functions that came after the oldest version of Android that apps run on.

use std::ffi::{CStr, c_void};
use std::ptr::NonNull;

pub(crate) fn find_function(name: &CStr) -> Option<NonNull<c_void>> {
    // SAFETY: the name is a C string.
    NonNull::new(unsafe { libc::dlsym(libc::RTLD_DEFAULT, name.as_ptr()) })
}
