//! Rules of an app for where the children of an element go, which `Element::arrange` takes in the
//! place of the ones of rows and columns.
//!
//! ```
//! use std::rc::Rc;
//!
//! use aratu_ui::arrange::{Arrange, Children, Room, Size};
//! use aratu_ui::{Element, column};
//!
//! struct Stairs;
//!
//! impl Arrange for Stairs {
//!     fn size(&self, _: Room, children: &mut Children<'_>) -> Size {
//!         let all = children.all().into_iter();
//!         let sizes = all.map(|child| children.size(child, Room::FREE));
//!         sizes.fold(Size::default(), |all, step| {
//!             Size::new(all.width + step.width, all.height + step.height)
//!         })
//!     }
//!
//!     fn place(&self, _: Room, _: Size, children: &mut Children<'_>) {
//!         let [mut x, mut y] = [0.0; 2];
//!         for child in children.all() {
//!             let Size { width, height } = children.size(child, Room::FREE);
//!             children.place(child, [x, y, width, height]);
//!             (x, y) = (x + width, y + height);
//!         }
//!     }
//! }
//!
//! fn stairs(steps: Vec<Element>) -> Element {
//!     column().arrange(Rc::new(Stairs)).children(steps)
//! }
//! ```

pub use aratu_layout::{Arrange, Axis, Child, Children, Extent, Inside, Room, Size, StyleRef};
