use aratu_reactive::owner;
use aratu_shell::NativeView;

use crate::Element;

/// A `UIView`, `NSView` or Android `View`, created when the element is mounted, with the size of the
/// element. What its events change in the thread of the app is drawn by itself.
#[track_caller]
pub fn native(view: NativeView) -> Element {
    let made_in = owner();
    Element::from_native_view(view.within(move |make| match made_in {
        Some(scope) => scope.run(make),
        None => make(),
    }))
}
