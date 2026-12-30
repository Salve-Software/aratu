//! A view whose layer is an `AVPlayerLayer`: the compositor gets the frames of the film as they are.

use std::ffi::c_void;

use aratu_system::text_of_framework;
use aratu_ui::{NativeView, on_cleanup};
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, NSObject};
use objc2::{MainThreadMarker, MainThreadOnly, class, define_class, extern_class, msg_send};
use objc2_core_foundation::CGRect;
use objc2_foundation::NSString;

use super::observer::{IS_READY_FOR_DISPLAY, Observer};

#[cfg(target_os = "ios")]
extern_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "UIView"]
    struct SystemView;
);

#[cfg(target_os = "macos")]
extern_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "NSView"]
    struct SystemView;
);

// Asks for the value that there is already, too.
const INITIAL: usize = 1 << 2;

define_class!(
    // SAFETY: the views of both systems may be subclassed, and `FilmView` has no `Drop`.
    #[unsafe(super(SystemView, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "AratuFilmView"]
    struct FilmView;

    impl FilmView {
        #[unsafe(method(layerClass))]
        fn layer_class() -> &'static AnyClass {
            class!(AVPlayerLayer)
        }
    }
);

pub(super) fn view_of(player: Retained<AnyObject>, observer: Retained<Observer>) -> NativeView {
    NativeView::new(move |main| {
        let (view, layer) = view_with_layer(main);
        let key = NSString::from_str(IS_READY_FOR_DISPLAY);
        // SAFETY: the layer has these properties, and keeps its observer until the cleanup.
        unsafe {
            let _: () = msg_send![&*layer, setVideoGravity: text_of_framework(c"AVLayerVideoGravityResize")];
            let _: () = msg_send![&*layer, setPlayer: &*player];
            let _: () = msg_send![
                &*layer,
                addObserver: &*observer,
                forKeyPath: &*key,
                options: INITIAL,
                context: std::ptr::null_mut::<c_void>()
            ];
        }
        on_cleanup(move || {
            let nobody: Option<&AnyObject> = None;
            // SAFETY: the observer was added above, and the layer may have no player.
            unsafe {
                let _: () = msg_send![&*layer, removeObserver: &*observer, forKeyPath: &*key];
                let _: () = msg_send![&*layer, setPlayer: nobody];
            }
        });
        view
    })
}

fn view_with_layer(main: MainThreadMarker) -> (Retained<AnyObject>, Retained<AnyObject>) {
    // SAFETY: these are the initializer and the properties of a view.
    unsafe {
        let view: Retained<FilmView> =
            msg_send![FilmView::alloc(main), initWithFrame: CGRect::ZERO];
        #[cfg(target_os = "macos")]
        {
            let layer: Retained<AnyObject> = msg_send![class!(AVPlayerLayer), new];
            let _: () = msg_send![&*view, setLayer: &*layer];
            let _: () = msg_send![&*view, setWantsLayer: true];
        }
        #[cfg(target_os = "ios")]
        let _: () = msg_send![&*view, setUserInteractionEnabled: false];
        let layer: Retained<AnyObject> = msg_send![&*view, layer];
        (Retained::cast_unchecked(view), layer)
    }
}
