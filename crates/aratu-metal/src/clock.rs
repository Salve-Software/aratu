use std::cell::Cell;
use std::time::{Duration, Instant};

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

/// How long a refresh takes until the display tells.
const REFRESH: Duration = Duration::from_nanos(16_666_667);

/// What a refresh calls, when the last one came and how long it takes.
struct Beat {
    tick: Box<dyn Fn()>,
    came: Cell<Option<Instant>>,
    refresh: Cell<Duration>,
}

define_class!(
    // SAFETY: `NSObject` asks nothing of its subclasses, and `Ticker` has no `Drop`.
    #[unsafe(super(NSObject))]
    #[ivars = Beat]
    struct Ticker;

    impl Ticker {
        #[unsafe(method(tick:))]
        fn tick(&self, link: &CADisplayLink) {
            let Beat { tick, came, refresh } = self.ivars();
            let takes = Duration::try_from_secs_f64(link.targetTimestamp() - link.timestamp());
            refresh.set(takes.unwrap_or(REFRESH));
            came.set(Some(Instant::now()));
            tick();
        }
    }
);

/// The vsync of the display the window is on: calls `tick` on the main thread at every refresh.
pub struct FrameClock {
    link: Retained<CADisplayLink>,
    ticker: Retained<Ticker>,
    window: RawWindowHandle,
}

impl FrameClock {
    /// Starts out stopped. `None` off the main thread or on a system with no per-view display link.
    pub fn new(window: RawWindowHandle, tick: impl Fn() + 'static) -> Option<Self> {
        MainThreadMarker::new()?;
        let ticker = Ticker::alloc().set_ivars(Beat {
            tick: Box::new(tick),
            came: Cell::new(None),
            refresh: Cell::new(REFRESH),
        });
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
        Some(Self {
            link,
            ticker,
            window,
        })
    }

    /// How long until a frame may begin by itself; `None` when the clock ticks or nobody would see.
    pub fn wait_after(&self, drawn: Instant) -> Option<Duration> {
        let Beat { came, refresh, .. } = self.ticker.ivars();
        let refresh = refresh.get();
        let ticks = came.get().is_some_and(|came| came.elapsed() < 2 * refresh);
        let apart = refresh / 2;
        (!ticks && self.is_shown()).then(|| apart.saturating_sub(drawn.elapsed()))
    }

    /// Whether anybody can see the window; its clock does not tick when not.
    fn is_shown(&self) -> bool {
        match self.window {
            RawWindowHandle::AppKit(handle) => {
                // SAFETY: the handle names the window's `NSView`, which winit keeps alive for as
                // long as the window exists; a view has a `window` or nil, whose `occlusionState`
                // is a bitmask.
                let state: usize = unsafe {
                    let view: &AnyObject = handle.ns_view.cast().as_ref();
                    let window: Option<Retained<AnyObject>> = msg_send![view, window];
                    window.map_or(0, |window| msg_send![&*window, occlusionState])
                };
                const VISIBLE: usize = 1 << 1;
                state & VISIBLE != 0
            }
            RawWindowHandle::UiKit(_) => {
                // SAFETY: the shared application is there once a window is, and has an
                // `applicationState`, an integer.
                let state: isize = unsafe {
                    let app: Retained<AnyObject> =
                        msg_send![objc2::class!(UIApplication), sharedApplication];
                    msg_send![&*app, applicationState]
                };
                const BACKGROUND: isize = 2;
                state != BACKGROUND
            }
            _ => false,
        }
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
