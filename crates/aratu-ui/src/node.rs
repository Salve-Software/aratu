//! Elements that are changed by hand, for a layer that has a tree of its own.

use aratu_scene::{Corners, Rect, Rgba};

use crate::host::edits;
use crate::host::nodes::NodeRef;
use crate::{Element, IntoProp};

/// An element that is put, changed and taken out by hand, and is but a number after `remove`. How it
/// looks and moves takes a value, or a signal or a closure that is followed until the next one.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Node(pub(crate) NodeRef);

impl Node {
    /// Makes an element, which waits until it is put in another. Its children may be described in it
    /// or put later.
    pub fn new(element: impl Into<Element>) -> Self {
        Self(edits::add(element.into()))
    }

    /// Makes an element whose description creates signals or effects. They end with it.
    pub fn build(describe: impl FnOnce() -> Element) -> Self {
        Self(edits::build(describe))
    }

    /// Puts an element as the last one in this. If it is elsewhere, it moves.
    pub fn append(self, child: Self) {
        edits::put(self.0, child.0, None);
    }

    /// Puts an element in this, right before another that is in it.
    pub fn insert_before(self, child: Self, next: Self) {
        edits::put(self.0, child.0, Some(next.0));
    }

    /// Takes the element out for good, with all that is in it.
    pub fn remove(self) {
        edits::take_out(self.0);
    }

    /// Describes the element again. It keeps its place, its children, its focus and how far it
    /// scrolled, and all the rest becomes what `element` says. The rows that a list has stay.
    pub fn describe(self, element: impl Into<Element>) {
        edits::describe(self.0, element.into());
    }

    pub fn is_alive(self) -> bool {
        edits::is_alive(self.0)
    }

    pub fn set_text(self, text: impl Into<String>) {
        edits::write(self.0, text.into());
    }

    pub fn set_color<Kind>(self, color: impl IntoProp<Rgba, Kind>) {
        edits::ink(self.0, color.into_prop().0);
    }

    /// Paints an image in one color, or in its own again. In a field, it is the color of the caret.
    pub fn set_tint(self, color: impl Into<Option<Rgba>>) {
        edits::tint(self.0, color.into());
    }

    /// Sets the background, also of an element that had none, or a gradient. A transparent one is as
    /// good as none.
    pub fn set_background<Kind>(self, color: impl IntoProp<Rgba, Kind>) {
        edits::fill(self.0, color.into_prop().0);
    }

    pub fn set_border<WidthKind, ColorKind>(
        self,
        width: impl IntoProp<f32, WidthKind>,
        color: impl IntoProp<Rgba, ColorKind>,
    ) {
        edits::border(self.0, width.into_prop().0, color.into_prop().0);
    }

    pub fn set_radius<Kind>(self, radius: impl IntoProp<f32, Kind>) {
        edits::radius(self.0, radius.into_prop().0);
    }

    /// Gives some corners another radius than the others have.
    pub fn set_corner_radius(self, corners: Corners, radius: f32) {
        edits::round(self.0, |radii| radii.with(corners, radius));
    }

    /// Changes the layout: `change` gets an element with the current one, and may return it with
    /// other properties, or another element whose layout takes its place.
    pub fn set_layout(self, change: impl FnOnce(Element) -> Element) {
        if let Some(before) = edits::with_layout_of(self.0) {
            edits::set_layout(self.0, change(before));
        }
    }

    /// Shows the element only as much as another is opaque over it, as `mask` does. The one that did
    /// so before waits as it is, to be put again or removed.
    pub fn set_mask(self, mask: impl Into<Option<Self>>) {
        edits::mask(self.0, mask.into().map(|mask| mask.0));
    }

    /// Moves the element by points, without affecting layout. One that first moves, fades or turns
    /// once it is there is painted over the elements after it from then on.
    pub fn set_offset<Kind>(self, by: impl IntoProp<[f32; 2], Kind>) {
        edits::offset(self.0, by.into_prop().0);
    }

    /// Sets the opacity of the element and of what is in it, from 0 to 1.
    pub fn set_opacity<Kind>(self, opacity: impl IntoProp<f32, Kind>) {
        edits::opacity(self.0, opacity.into_prop().0);
    }

    /// Scales the element and what is in it about its center.
    pub fn set_scale<Kind>(self, by: impl IntoProp<f32, Kind>) {
        edits::scale(self.0, by.into_prop().0);
    }

    /// Like `set_scale`, by one factor across and another down.
    pub fn set_scale_axes<Kind>(self, by: impl IntoProp<[f32; 2], Kind>) {
        edits::scale_axes(self.0, by.into_prop().0);
    }

    /// Rotates the element and what is in it clockwise about its center.
    pub fn set_rotation<Kind>(self, radians: impl IntoProp<f32, Kind>) {
        edits::rotation(self.0, radians.into_prop().0);
    }

    /// Returns where the element is in the window, in points. What changed is laid out first, so it
    /// is right before anything is drawn.
    pub fn frame(self) -> Option<Rect> {
        edits::frame_at_once(self.0)
    }

    /// Returns whether the content has somewhere to go now, across and down. One that was asked to
    /// scroll and fits has not.
    pub fn scrolls(self) -> [bool; 2] {
        edits::scrolls_at_once(self.0)
    }

    /// Returns a number that `from_id` turns back into the node, to pass it through another language.
    pub fn id(self) -> u64 {
        self.0.id()
    }

    /// Returns the node with a number that `id` gave.
    pub fn from_id(id: u64) -> Self {
        Self(NodeRef::from_id(id))
    }
}

impl Element {
    /// Adds a node as a child. If it is elsewhere, it moves. When this goes, as the row of a list
    /// does, the node leaves it and waits as it is, to be put again or removed.
    pub fn node(mut self, node: Node) -> Self {
        self.push_node(node.0);
        self
    }
}
