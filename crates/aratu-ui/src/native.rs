//! Views of the system's among the elements.

use aratu_reactive::owner;
use aratu_shell::NativeView;

use crate::Element;

/// A view of the system's, made once the element is on the screen, as large as the element is laid
/// out: give it a size, or have it `grow`. It takes the touches on it by itself, unless an element
/// is over it there, and is over the element's own background. What makes it runs where the element
/// was made: an effect in it lasts as long as the element does.
pub fn native(view: NativeView) -> Element {
    let made_in = owner();
    Element::of_guest(view.within(move |make| match made_in {
        Some(scope) => scope.run(make),
        None => make(),
    }))
}
