//! The files that a page asks for on macOS. iOS asks for them itself.

use block2::{DynBlock, RcBlock};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};

const RESPONSE_OK: isize = 1;

pub(super) fn choose(
    page: &AnyObject,
    parameters: &AnyObject,
    on_chosen: &DynBlock<dyn Fn(*mut AnyObject)>,
) {
    // SAFETY: `NSView` has `window`, which may be nil.
    let window: Option<Retained<AnyObject>> = unsafe { msg_send![page, window] };
    let Some(window) = window else {
        on_chosen.call((std::ptr::null_mut(),));
        return;
    };
    // SAFETY: the parameters are `WKOpenPanelParameters`, and this is the main thread.
    let panel: Retained<AnyObject> = unsafe {
        let panel: Retained<AnyObject> = msg_send![class!(NSOpenPanel), openPanel];
        let many: bool = msg_send![parameters, allowsMultipleSelection];
        let directories: bool = msg_send![parameters, allowsDirectories];
        let _: () = msg_send![&*panel, setAllowsMultipleSelection: many];
        let _: () = msg_send![&*panel, setCanChooseDirectories: directories];
        panel
    };
    let (on_chosen, chosen_in) = (on_chosen.copy(), panel.clone());
    let on_close = RcBlock::new(move |response: isize| {
        // SAFETY: the panel has an array of URLs once it is closed.
        let files: Retained<AnyObject> = unsafe { msg_send![&*chosen_in, URLs] };
        let chosen = (response == RESPONSE_OK).then_some(&files);
        let chosen = chosen.map_or(std::ptr::null_mut(), |files| {
            Retained::as_ptr(files).cast_mut()
        });
        on_chosen.call((chosen,));
    });
    // SAFETY: the panel copies the block, and calls it once.
    unsafe {
        let () = msg_send![
            &*panel,
            beginSheetModalForWindow: &*window,
            completionHandler: &*on_close
        ];
    }
}
