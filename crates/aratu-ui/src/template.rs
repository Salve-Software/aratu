//! Elements that are described once and made many times.

use std::cell::RefCell;

use crate::Element;
use crate::host::edits;
use crate::host::templates::Mold;
use crate::node::Node;

/// An element with all that is in it, described once and made many times. A copy costs a part of what
/// describing it again does.
///
/// ```
/// # use aratu_ui::{Headless, Template, column, element_ref, row, text};
/// # let list = element_ref();
/// # let _app = Headless::new(100.0, 100.0, 1.0, move || column().reference(list));
/// # let list = list.node().unwrap();
/// let card = Template::new(row().padding(8.0).child(text("")).child(row().size(4.0, 4.0)));
/// for name in ["Ana", "Bia"] {
///     let copy = card.copy();
///     copy.nth(1).set_text(name);
///     list.append(copy);
/// }
/// ```
pub struct Template(RefCell<Mold>);

impl Template {
    /// Takes the element as it is described. It panics when something in it cannot be copied: what
    /// reads signals, hears gestures or makes its own content. Describe that in the copies.
    #[track_caller]
    pub fn new(element: impl Into<Element>) -> Self {
        let mold = edits::mold(element.into());
        match mold {
            Ok(mold) => Self(RefCell::new(mold)),
            Err(what) => panic!("{what} in a template: describe it again in its copies"),
        }
    }

    /// Makes a copy, which waits until it is put in another element, as a new node does.
    pub fn copy(&self) -> Node {
        Node(edits::copy(&mut self.0.borrow_mut()))
    }

    /// Returns how many elements are in a copy, itself included.
    pub fn count(&self) -> usize {
        self.0.borrow().count()
    }
}

impl Node {
    /// Returns an element inside of a copy of a template, by its place in the order they are
    /// described: the copy is at 0, its first child at 1. Their numbers follow each other too.
    pub fn nth(self, place: usize) -> Self {
        Self(self.0.after(place))
    }
}
