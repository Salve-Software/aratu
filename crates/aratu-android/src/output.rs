//! What the app prints, in the log of the system.

use std::ffi::{CStr, CString};
use std::fs::File;
use std::io::{BufRead, BufReader};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::sync::Once;
use std::thread;

use crate::threads::ThreadRole;

const TAG: &CStr = c"RustStdoutStderr";

pub(crate) fn send_to_log() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        if let Some(printed) = take_output() {
            let forward = || {
                ThreadRole::Works.take();
                forward(BufReader::new(printed));
            };
            let _ = thread::Builder::new()
                .name("aratu-log".into())
                .spawn(forward);
        }
    });
}

fn take_output() -> Option<File> {
    let mut ends = [0; 2];
    // SAFETY: the array has room for both ends of the pipe, which are nobody else's.
    let [reader, writer] = unsafe {
        if libc::pipe2(ends.as_mut_ptr(), libc::O_CLOEXEC) != 0 {
            return None;
        }
        ends.map(|end| OwnedFd::from_raw_fd(end))
    };
    for output in [libc::STDOUT_FILENO, libc::STDERR_FILENO] {
        // SAFETY: both descriptors are open, and the outputs are for this process to change.
        unsafe { libc::dup2(writer.as_raw_fd(), output) };
    }
    Some(reader.into())
}

fn forward(mut printed: BufReader<File>) {
    let mut line = Vec::new();
    while printed
        .read_until(b'\n', &mut line)
        .is_ok_and(|read| read > 0)
    {
        line.retain(|byte| *byte != 0 && *byte != b'\n');
        if let Ok(text) = CString::new(std::mem::take(&mut line)) {
            let priority = ndk_sys::android_LogPriority::ANDROID_LOG_INFO.0;
            // SAFETY: both texts are valid C strings.
            unsafe { ndk_sys::__android_log_write(priority as i32, TAG.as_ptr(), text.as_ptr()) };
        }
    }
}
