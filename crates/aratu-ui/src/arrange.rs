//! Rules of an app for where the children of an element go, which `Element::arrange` takes in the
//! place of the ones of rows and columns.
//!
//! ```
//! use std::rc::Rc;
//!
//! use aratu_ui::arrange::{Arrange, Children, Room};
//! use aratu_ui::{Element, column};
//!
//! struct Stairs;
//!
//! impl Arrange for Stairs {
//!     fn size(&self, _: Room, children: &mut Children<'_>) -> [f32; 2] {
//!         let sizes = (0..children.len()).map(|child| children.size(child, Room::FREE));
//!         sizes.fold([0.0; 2], |[x, y], [width, height]| [x + width, y + height])
//!     }
//!
//!     fn place(&self, _: Room, _: [f32; 2], children: &mut Children<'_>) {
//!         let [mut x, mut y] = [0.0; 2];
//!         for child in 0..children.len() {
//!             let [width, height] = children.size(child, Room::FREE);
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

pub use aratu_layout::{Arrange, Axis, Children, Extent, Inside, Room, StyleRef};
