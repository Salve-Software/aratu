use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{AnyThread, DefinedClass, MainThreadMarker, define_class, msg_send, sel};
use objc2_foundation::{NSRunLoop, NSRunLoopCommonModes};
use objc2_quartz_core::{CADisplayLink, CAFrameRateRange};
use raw_window_handle::RawWindowHandle;

const RATE: CAFrameRateRange = CAFrameRateRange {
    minimum: 80.0,
    maximum: 120.0,
    preferred: 120.0,
};

define_class!(
    // SAFETY: `NSObject` asks nothing of its subclasses, and `Ticker` has no `Drop`.
    #[unsafe(super(NSObject))]
    #[ivars = Box<dyn Fn()>]
    struct Ticker;

    impl Ticker {
        #[unsafe(method(tick:))]
        fn tick(&self, _link: &CADisplayLink) {
            (self.ivars())();
        }
    }
);

/// The vsync of the display the window is on: calls `tick` on the main thread at every refresh.
pub struct FrameClock {
    link: Retained<CADisplayLink>,
}

impl FrameClock {
    /// Starts out stopped. `None` off the main thread or on a system with no per-view display link.
    pub fn new(window: RawWindowHandle, tick: impl Fn() + 'static) -> Option<Self> {
        MainThreadMarker::new()?;
        let ticker = Ticker::alloc().set_ivars(Box::new(tick) as Box<dyn Fn()>);
        // SAFETY: `init` is the designated initializer of `NSObject`, the superclass.
        let ticker: Retained<Ticker> = unsafe { msg_send![super(ticker), init] };

        let link = match window {
            RawWindowHandle::AppKit(handle) => {
                // SAFETY: the handle names the window's `NSView`, which winit keeps alive
                // for as long as the window exists.
                let view: &AnyObject = unsafe { handle.ns_view.cast().as_ref() };
                let create = sel!(displayLinkWithTarget:selector:);
                // SAFETY: every object answers `respondsToSelector:` with a BOOL.
                let supported: bool = unsafe { msg_send![view, respondsToSelector: create] };
                if !supported {
                    return None;
                }
                // SAFETY: `NSView` has this method from macOS 14 on, checked above. It takes
                // an object and a selector of one argument, which `tick:` is, and returns a
                // display link or nil.
                let link: Option<Retained<CADisplayLink>> = unsafe {
                    msg_send![view, displayLinkWithTarget: &*ticker, selector: sel!(tick:)]
                };
                link?
            }
            // SAFETY: `tick:` takes the link as its only argument, as this constructor asks.
            RawWindowHandle::UiKit(_) => unsafe {
                CADisplayLink::displayLinkWithTarget_selector(&ticker, sel!(tick:))
            },
            _ => return None,
        };
        link.setPreferredFrameRateRange(RATE);
        link.setPaused(true);
        // SAFETY: this is the main thread, checked above, and the link is in no run loop yet.
        unsafe { link.addToRunLoop_forMode(&NSRunLoop::mainRunLoop(), NSRunLoopCommonModes) };
        Some(Self { link })
    }

    pub fn set_running(&self, running: bool) {
        if self.link.isPaused() == running {
            self.link.setPaused(!running);
        }
    }
}

impl Drop for FrameClock {
    fn drop(&mut self) {
        self.link.invalidate();
    }
}
