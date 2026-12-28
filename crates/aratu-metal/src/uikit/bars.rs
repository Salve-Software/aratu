//! The status bar and the home indicator, which an app hides for a photo or a drawing.

use std::cell::Cell;

use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{MainThreadOnly, class, define_class, extern_class, msg_send};
use objc2_core_foundation::CGSize;

use super::view::{EdgeInsets, request_layout};
use super::{Responder, VIEW, controller_of};
use crate::host::after_host;
use crate::host::turns::AppId;
#[cfg(hosted)]
use crate::host::turns::Kept;

const FADE: isize = 1;
const LIGHT_CONTENT: isize = 1;
const DARK_CONTENT: isize = 3;
const FADE_SECONDS: f64 = 0.25;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Bars {
    Shown,
    Hidden,
    Returning { call: u32 },
}

thread_local! {
    static BARS: Cell<Bars> = const { Cell::new(Bars::Shown) };
    static CALLS: Cell<u32> = const { Cell::new(0) };
    static STYLE: Cell<isize> = const { Cell::new(0) };
    static LAST_SHOWN: Cell<Option<(CGSize, EdgeInsets)>> = const { Cell::new(None) };
}

extern_class!(
    #[unsafe(super(Responder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "UIViewController"]
    pub(super) struct ViewController;
);

define_class!(
    // SAFETY: `UIViewController` may be subclassed, and `RootController` has no `Drop`.
    #[unsafe(super(ViewController, Responder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "AratuRootController"]
    pub(super) struct RootController;

    impl RootController {
        // UIKit has none on an iPhone that lies on its side.
        #[unsafe(method(prefersStatusBarHidden))]
        fn hides_status_bar(&self) -> bool {
            // SAFETY: `UIViewController` implements it with this signature.
            BARS.get() == Bars::Hidden || unsafe { msg_send![super(self), prefersStatusBarHidden] }
        }

        #[unsafe(method(prefersHomeIndicatorAutoHidden))]
        fn hides_home_indicator(&self) -> bool {
            BARS.get() == Bars::Hidden
        }

        #[unsafe(method(preferredStatusBarStyle))]
        fn status_bar_style(&self) -> isize {
            style()
        }

        #[unsafe(method(preferredStatusBarUpdateAnimation))]
        fn status_bar_animation(&self) -> isize {
            FADE
        }
    }
);

#[cfg(hosted)]
pub(super) fn keep_per_app(kept: &mut Kept) {
    kept.cell(&BARS, Bars::Shown);
    kept.cell(&CALLS, 0);
    kept.cell(&STYLE, 0);
    kept.cell(&LAST_SHOWN, None);
}

#[cfg(hosted)]
pub(super) fn are_hidden() -> bool {
    BARS.get() == Bars::Hidden
}

pub(super) fn style() -> isize {
    STYLE.get()
}

/// Has the status bar be light or dark, or as the phone has it for its appearance.
pub fn set_status_bar(is_light: Option<bool>) {
    after_host(move || {
        STYLE.set(match is_light {
            None => 0,
            Some(true) => LIGHT_CONTENT,
            Some(false) => DARK_CONTENT,
        });
        let view = VIEW.with_borrow(Clone::clone);
        if let Some(controller) = view.and_then(|view| controller_of(&view)) {
            fade(controller, || ());
        }
    });
}

/// Hides the bars, or shows them again. What the host is told of the safe area stays as it is.
pub fn set_bars_hidden(is_hidden: bool) {
    after_host(move || {
        let call = CALLS.get().wrapping_add(1);
        CALLS.set(call);
        BARS.set(if is_hidden {
            Bars::Hidden
        } else {
            Bars::Returning { call }
        });
        let Some(view) = VIEW.with_borrow(Clone::clone) else {
            return;
        };
        if let Some(controller) = controller_of(&view) {
            fade(controller, move || show_again_after(call));
        }
    });
}

fn show_again_after(call: u32) {
    if BARS.get() == (Bars::Returning { call }) {
        BARS.set(Bars::Shown);
        request_layout();
    }
}

fn fade(controller: Retained<AnyObject>, on_end: impl Fn() + Copy + Send + 'static) {
    let shown = controller.clone();
    let fade = RcBlock::new(move || {
        // SAFETY: a view controller has both methods.
        unsafe {
            let _: () = msg_send![&*shown, setNeedsStatusBarAppearanceUpdate];
            let _: () = msg_send![&*shown, setNeedsUpdateOfHomeIndicatorAutoHidden];
        }
    });
    let app = AppId::current();
    let on_end = RcBlock::new(move |_is_over: objc2::runtime::Bool| app.run_soon(on_end));
    // SAFETY: the class method copies the blocks, which have the signatures that it takes.
    unsafe {
        let _: () = msg_send![
            class!(UIView),
            animateWithDuration: FADE_SECONDS,
            animations: &*fade,
            completion: &*on_end
        ];
    }
}

// The safe area that the view has with the bars, as it was when they last showed at this size.
pub(super) fn insets_with_bars(size: CGSize, now: EdgeInsets) -> EdgeInsets {
    if BARS.get() == Bars::Shown {
        LAST_SHOWN.set(Some((size, now)));
        return now;
    }
    let last = LAST_SHOWN.get().filter(|(of, _)| *of == size);
    last.map_or(now, |(_, last)| now.at_least(last))
}
