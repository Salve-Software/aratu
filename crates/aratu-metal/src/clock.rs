use std::cell::Cell;
use std::time::{Duration, Instant};

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{AnyThread, DefinedClass, MainThreadMarker, define_class, msg_send, sel};
use objc2_foundation::{NSRunLoop, NSRunLoopCommonModes};
use objc2_quartz_core::{CACurrentMediaTime, CADisplayLink, CAFrameRateRange};
use raw_window_handle::RawWindowHandle;

use crate::host::turns::AppId;

const RATE: CAFrameRateRange = CAFrameRateRange {
    minimum: 80.0,
    maximum: 120.0,
    preferred: 120.0,
};

const DEFAULT_INTERVAL: Duration = Duration::from_nanos(16_666_667);

fn screen_interval(window: RawWindowHandle) -> Option<Duration> {
    let view: &AnyObject = match window {
        // SAFETY: the handle names the window's `NSView`, alive as long as the window.
        RawWindowHandle::AppKit(handle) => unsafe { handle.ns_view.cast().as_ref() },
        // SAFETY: as above, for the `UIView`.
        RawWindowHandle::UiKit(handle) => unsafe { handle.ui_view.cast().as_ref() },
        _ => return None,
    };
    // SAFETY: both kinds of views have a window, whose screen has this property.
    let rate: isize = unsafe {
        let window: Option<Retained<AnyObject>> = msg_send![view, window];
        let screen: Option<Retained<AnyObject>> = msg_send![&*window?, screen];
        msg_send![&*screen?, maximumFramesPerSecond]
    };
    let rate = u32::try_from(rate).ok().filter(|rate| *rate > 0)?;
    Some(Duration::from_secs(1) / rate)
}

// `UITouch` and `NSEvent` count from the same start as Core Animation.
pub(crate) fn instant(media_time: f64) -> Instant {
    let (now, left) = (Instant::now(), media_time - CACurrentMediaTime());
    let span = Duration::try_from_secs_f64(left.abs()).unwrap_or_default();
    if left > 0.0 {
        now + span
    } else {
        now.checked_sub(span).unwrap_or(now)
    }
}

struct TickerState {
    app: AppId,
    tick: Box<dyn Fn()>,
    last_tick: Cell<Option<Instant>>,
    interval: Cell<Duration>,
}

define_class!(
    // SAFETY: `NSObject` asks nothing of its subclasses, and `Ticker` has no `Drop`.
    #[unsafe(super(NSObject))]
    #[ivars = TickerState]
    struct Ticker;

    impl Ticker {
        #[unsafe(method(tick:))]
        fn tick(&self, link: &CADisplayLink) {
            let state = self.ivars();
            let seconds = link.targetTimestamp() - link.timestamp();
            let interval = Duration::try_from_secs_f64(seconds).unwrap_or(DEFAULT_INTERVAL);
            state.interval.set(interval);
            state.last_tick.set(Some(Instant::now()));
            if let Some(_turn) = state.app.begin_turn() {
                (state.tick)();
            }
        }
    }
);

/// The vsync of the display that shows the window; calls `tick` on the main thread.
pub struct FrameClock {
    link: Retained<CADisplayLink>,
    ticker: Retained<Ticker>,
    window: RawWindowHandle,
}

impl FrameClock {
    /// Creates a stopped clock. Returns `None` off the main thread or when there is no per-view
    /// display link.
    pub fn new(window: RawWindowHandle, tick: impl Fn() + 'static) -> Option<Self> {
        MainThreadMarker::new()?;
        let ticker = Ticker::alloc().set_ivars(TickerState {
            app: AppId::current(),
            tick: Box::new(tick),
            last_tick: Cell::new(None),
            interval: Cell::new(screen_interval(window).unwrap_or(DEFAULT_INTERVAL)),
        });
        // SAFETY: `init` is the designated initializer of `NSObject`, the superclass.
        let ticker: Retained<Ticker> = unsafe { msg_send![super(ticker), init] };

        let link = match window {
            RawWindowHandle::AppKit(handle) => {
                // SAFETY: the handle names the window's `NSView`, alive as long as the window.
                let view: &AnyObject = unsafe { handle.ns_view.cast().as_ref() };
                let create = sel!(displayLinkWithTarget:selector:);
                // SAFETY: every object answers `respondsToSelector:` with a BOOL.
                let supported: bool = unsafe { msg_send![view, respondsToSelector: create] };
                if !supported {
                    return None;
                }
                // SAFETY: `NSView` has this method, checked above, and `tick:` takes one argument.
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

    /// Returns the delay until the next frame when the clock is stopped, or `None` when it is
    /// running or the window is hidden.
    pub fn delay_after(&self, drawn: Instant) -> Option<Duration> {
        let state = self.ticker.ivars();
        let interval = state.interval.get();
        let last_tick = state.last_tick.get();
        let is_ticking = last_tick.is_some_and(|tick| tick.elapsed() < 2 * interval);
        if is_ticking || !self.is_window_visible() {
            return None;
        }
        Some((interval / 2).saturating_sub(drawn.elapsed()))
    }

    fn is_window_visible(&self) -> bool {
        match self.window {
            RawWindowHandle::AppKit(handle) => {
                // SAFETY: the handle names the window's `NSView`, alive as long as the window.
                let state: usize = unsafe {
                    let view: &AnyObject = handle.ns_view.cast().as_ref();
                    let window: Option<Retained<AnyObject>> = msg_send![view, window];
                    window.map_or(0, |window| msg_send![&*window, occlusionState])
                };
                const VISIBLE: usize = 1 << 1;
                state & VISIBLE != 0
            }
            RawWindowHandle::UiKit(_) => {
                // SAFETY: the shared application exists once a window does.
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
