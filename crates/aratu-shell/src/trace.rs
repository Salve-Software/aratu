//! Parts of what the app does, as the system's tracer shows them while it records.

use std::ffi::CStr;
use std::marker::PhantomData;

/// A part of what a thread does, until it is dropped; a check is all it costs while nobody records.
#[must_use = "a part ends when it is dropped"]
pub struct Part {
    name: Option<&'static CStr>,
    thread: PhantomData<*const ()>,
}

/// Begins a part named `name`, which Perfetto and Instruments show while they record.
pub fn part(name: &'static CStr) -> Part {
    #[cfg(target_os = "android")]
    let on = aratu_android::trace::begin(name);
    #[cfg(target_vendor = "apple")]
    let on = aratu_metal::trace::begin(name);
    #[cfg(not(any(target_os = "android", target_vendor = "apple")))]
    let on = false;
    Part {
        name: on.then_some(name),
        thread: PhantomData,
    }
}

impl Drop for Part {
    fn drop(&mut self) {
        let Some(name) = self.name else {
            return;
        };
        #[cfg(target_os = "android")]
        {
            let _ = name;
            aratu_android::trace::end();
        }
        #[cfg(target_vendor = "apple")]
        aratu_metal::trace::end(name);
        #[cfg(not(any(target_os = "android", target_vendor = "apple")))]
        let _ = name;
    }
}

/// Does `work` as a part named `name`.
pub fn within<T>(name: &'static CStr, work: impl FnOnce() -> T) -> T {
    let _part = part(name);
    work()
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;

    #[test]
    #[ignore = "prints timings: cargo test --release -p aratu-shell time_ -- --ignored --nocapture"]
    fn time_parts_while_nothing_records() {
        const PARTS: u32 = 1_000_000;
        for _ in 0..3 {
            let start = Instant::now();
            for _ in 0..PARTS {
                drop(std::hint::black_box(part(c"frame")));
            }
            let each = start.elapsed().as_nanos() as f64 / f64::from(PARTS);
            println!("a part while nothing records: {each:.1} ns");
        }
    }
}
