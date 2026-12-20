use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_quartz_core::CALayer;
use raw_window_handle::RawWindowHandle;

use crate::gpu::Error;

/// The layer of the window's view, where the backends hang their own.
pub(crate) fn host_layer(window: RawWindowHandle) -> Result<Retained<CALayer>, Error> {
    let layer: Option<Retained<CALayer>> = match window {
        RawWindowHandle::AppKit(handle) => {
            // SAFETY: the handle names the window's `NSView`, which winit keeps alive for as
            // long as the window exists.
            let view: &AnyObject = unsafe { handle.ns_view.cast().as_ref() };
            // SAFETY: `NSView` has both methods; `layer` returns a `CALayer` or nil.
            unsafe {
                let _: () = msg_send![view, setWantsLayer: true];
                msg_send![view, layer]
            }
        }
        RawWindowHandle::UiKit(handle) => {
            // SAFETY: as above, for the `UIView`, whose `layer` is never nil.
            let view: &AnyObject = unsafe { handle.ui_view.cast().as_ref() };
            // SAFETY: `UIView` has `layer`, which returns a `CALayer`.
            unsafe { msg_send![view, layer] }
        }
        _ => None,
    };
    layer.ok_or(Error::UnsupportedWindow)
}
