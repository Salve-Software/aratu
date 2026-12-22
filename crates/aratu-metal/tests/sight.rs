//! Whether a window of the Mac's can be seen: run with `-- --ignored`, as it opens one.
#![expect(unsafe_code, reason = "asks Objective-C what is on the screen")]

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() {
    let asked = std::env::args().any(|argument| argument.ends_with("ignored"));
    if asked {
        mac::a_window_that_opens_behind_another_is_out_of_sight();
    }
    let how = if asked { "ok" } else { "ignored" };
    println!("test a_window_that_opens_behind_another_is_out_of_sight ... {how}");
}

#[cfg(target_os = "macos")]
mod mac {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::time::Duration;

    use aratu_metal::appkit::{self, Opening};
    use aratu_metal::host::{Geometry, Host, Standing, TouchPhase, due_after};
    use objc2::rc::Retained;
    use objc2::{MainThreadMarker, MainThreadOnly};
    use objc2_app_kit::{NSBackingStoreType, NSFloatingWindowLevel, NSWindow, NSWindowStyleMask};
    use objc2_foundation::{NSPoint, NSRect, NSSize};
    use raw_window_handle::RawWindowHandle;

    /// Stays behind a window of its own until it is told so, and closes once it is seen again.
    #[derive(Default)]
    struct Covered {
        cover: Option<Retained<NSWindow>>,
        told: Rc<RefCell<Vec<Standing>>>,
    }

    impl Host for Covered {
        fn attached(&mut self, _: RawWindowHandle, _: Geometry) {
            let window = NSWindow::alloc(MainThreadMarker::new().expect("the main thread"));
            // SAFETY: the window is not released when it closes, as it is owned here.
            let cover = unsafe {
                let cover = NSWindow::initWithContentRect_styleMask_backing_defer(
                    window,
                    NSRect::new(NSPoint::ZERO, NSSize::new(700.0, 700.0)),
                    NSWindowStyleMask::Borderless,
                    NSBackingStoreType::Buffered,
                    false,
                );
                cover.setReleasedWhenClosed(false);
                cover
            };
            cover.setLevel(NSFloatingWindowLevel);
            cover.center();
            cover.orderFrontRegardless();
            self.cover = Some(cover);
            due_after(Duration::from_secs(4));
        }

        fn resized(&mut self, _: Geometry) {}

        fn touch(&mut self, _: TouchPhase, _: Option<u32>, _: f32, _: f32) {}

        fn stands(&mut self, standing: Standing) {
            self.told.borrow_mut().push(standing);
            if standing != Standing::Hidden {
                return appkit::stop();
            }
            if let Some(cover) = self.cover.take() {
                cover.close();
            }
        }

        fn due(&mut self) {
            appkit::stop();
        }
    }

    pub(crate) fn a_window_that_opens_behind_another_is_out_of_sight() {
        let covered = Covered::default();
        let told = Rc::clone(&covered.told);
        let opening = Opening {
            title: "Covered".into(),
            size: [300.0, 200.0],
            resizable: false,
        };
        appkit::run(opening, Box::new(covered)).expect("a window");
        let told = told.borrow();
        assert_eq!(told[..], [Standing::Hidden, Standing::Active]);
    }
}
