use aratu_reactive::owner;
use aratu_shell::NativeView;

use crate::Element;

/// A `UIView`, `NSView` or Android `View`, created when the element is mounted. Its size is that of
/// the element.
#[track_caller]
pub fn native(view: NativeView) -> Element {
    let made_in = owner();
    Element::from_native_view(view.within(move |make| match made_in {
        Some(scope) => scope.run(make),
        None => make(),
    }))
}
