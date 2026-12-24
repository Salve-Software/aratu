//! Handles to mounted elements.

use aratu_reactive::{Signal, signal};
use aratu_scene::Rect;

use crate::host::coordinates::window_frame;
use crate::host::nodes::NodeRef;
use crate::{Element, Node};

/// A handle to an element, to ask where it is.
#[derive(Clone, Copy)]
pub struct ElementRef(Signal<Option<NodeRef>>);

/// Creates a handle for `Element::reference`.
pub fn element_ref() -> ElementRef {
    ElementRef(signal(None))
}

impl ElementRef {
    /// Returns where the element is in the window, in points, while it is mounted.
    pub fn frame(self) -> Option<Rect> {
        window_frame(self.0.get_untracked()?)
    }

    /// Returns the element as a node, to put others in it by hand, while it is mounted.
    pub fn node(self) -> Option<Node> {
        let node = self.0.get_untracked().map(Node);
        node.filter(|node| node.is_alive())
    }

    pub(crate) fn target(self) -> Option<NodeRef> {
        self.0.get_untracked()
    }

    pub(crate) fn set(self, node: NodeRef) {
        self.0.set_untracked(Some(node));
    }
}

impl Element {
    /// Makes the element the one that a handle refers to.
    pub fn reference(mut self, handle: ElementRef) -> Self {
        self.handlers.get_or_insert_default().reference = Some(handle);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Headless, column, row, scroll, show};

    #[test]
    fn a_handle_knows_where_its_element_is() {
        let (inside, is_shown, position) = (element_ref(), signal(true), signal(0.0));
        let mut app = Headless::new(400.0, 800.0, 2.0, move || {
            let target = move || row().size(60.0, 40.0).reference(inside);
            let rows = scroll()
                .size(200.0, 300.0)
                .position(position)
                .child(row().size(10.0, 100.0).shrink(0.0))
                .child(show(move || is_shown.get(), target))
                .child(row().size(10.0, 900.0).shrink(0.0));
            column().fill().padding(20.0).child(rows)
        });
        assert_eq!(inside.frame(), Some(Rect::new(20.0, 120.0, 60.0, 40.0)));

        position.set(30.0);
        app.settle();
        assert_eq!(inside.frame(), Some(Rect::new(20.0, 90.0, 60.0, 40.0)));

        is_shown.set(false);
        app.settle();
        assert_eq!(inside.frame(), None);
    }
}
