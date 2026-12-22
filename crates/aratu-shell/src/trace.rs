//! Spans for the system's tracers: Perfetto and Instruments.

use std::ffi::CStr;
use std::marker::PhantomData;

/// A span on this thread, which ends when it is dropped.
#[must_use = "a part ends when it is dropped"]
pub struct Span {
    name: Option<&'static CStr>,
    thread: PhantomData<*const ()>,
}

/// Begins a span.
pub fn span(name: &'static CStr) -> Span {
    #[cfg(target_os = "android")]
    let on = aratu_android::trace::begin(name);
    #[cfg(target_vendor = "apple")]
    let on = aratu_metal::trace::begin(name);
    #[cfg(not(any(target_os = "android", target_vendor = "apple")))]
    let on = false;
    Span {
        name: on.then_some(name),
        thread: PhantomData,
    }
}

impl Drop for Span {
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

/// Runs `work` in a span.
pub fn in_span<T>(name: &'static CStr, work: impl FnOnce() -> T) -> T {
    let _part = span(name);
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
                drop(std::hint::black_box(span(c"frame")));
            }
            let each = start.elapsed().as_nanos() as f64 / f64::from(PARTS);
            println!("a part while nothing records: {each:.1} ns");
        }
    }
}
