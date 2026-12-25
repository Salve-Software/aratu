//! Elements whose children are laid out by rules of their own, in the place of the ones of flexbox.

use crate::flow::Flow;
use crate::style::Axis;
use crate::style_ref::StyleRef;

/// How much room there is along an axis, in points.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Extent {
    /// So much, which is what the element gets.
    Exact(f32),
    AtMost(f32),
    /// As little as the content can do with.
    Least,
    /// As much as the content wants.
    Free,
}

/// The room for an element, from edge to edge. `whole` is the size of the element around it, which
/// fractions are of, and NaN where that is not known or no matter.
#[derive(Clone, Copy, Debug)]
pub struct Room {
    pub width: Extent,
    pub height: Extent,
    pub whole: [f32; 2],
}

impl Room {
    /// As much as the content wants.
    pub const FREE: Self = Self {
        width: Extent::Free,
        height: Extent::Free,
        whole: [f32::NAN; 2],
    };

    /// Returns the room for an element with a width, which is as tall as its content.
    pub fn of_width(width: f32) -> Self {
        Self {
            width: Extent::Exact(width),
            ..Self::FREE
        }
    }
}

/// Rules that lay out the children of an element. They are asked as often as it takes, and only what
/// they get may change what they say.
pub trait Arrange {
    /// Returns the size of the element in some room, from edge to edge. Where it is `AtMost` so much,
    /// it is not asked again for less, down to the size that it took: it has to be the same there.
    fn size(&self, room: Room, children: &mut Children<'_>) -> [f32; 2];

    /// Whether the element is as large as its content and no larger, so that what it took in a room
    /// without end is what it takes in any that is large enough.
    fn wraps_content(&self) -> bool {
        false
    }

    /// Whether an element with a style is laid out the same once the size that it took by itself along
    /// an axis is given to it, so that it is not asked again.
    fn is_same_if_given(&self, axis: Axis, own: StyleRef<'_>, inside: Inside) -> bool {
        let _ = (axis, own, inside);
        false
    }

    /// Places the children of the element, which has the size that it took in that room. The notes on
    /// them are the ones of `size` there. A child that is not placed has no size.
    fn place(&self, room: Room, size: [f32; 2], children: &mut Children<'_>);

    /// Returns how far the first line of text is from the top of the element, if there is one.
    fn baseline(&self, room: Room, size: [f32; 2], children: &mut Children<'_>) -> Option<f32> {
        let _ = (room, size, children);
        None
    }
}

/// What there is in an element, however deep. It may go on saying so after that is gone.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Inside {
    /// A length that is a fraction of what is around, or a ratio.
    pub has_fractions: bool,
    /// Something that grows, shrinks or has a basis, in a row and in a column.
    pub has_flexible: [bool; 2],
    pub(crate) has_most_in_flexbox: bool,
}

impl Inside {
    pub(crate) fn add(&mut self, other: Self) {
        self.has_fractions |= other.has_fractions;
        self.has_flexible[0] |= other.has_flexible[0];
        self.has_flexible[1] |= other.has_flexible[1];
        self.has_most_in_flexbox |= other.has_most_in_flexbox;
    }
}

/// The children of an element, without the hidden ones, by their place among them.
pub struct Children<'a> {
    pub(crate) flow: Flow<'a>,
    pub(crate) node: usize,
    pub(crate) first: usize,
    pub(crate) count: usize,
}

impl<'a> Children<'a> {
    pub fn len(&self) -> usize {
        self.count
    }

    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    fn node(&self, child: usize) -> usize {
        self.flow.arranged.kids[self.first + child].node as usize
    }

    /// Returns how many pixels there are in a point.
    pub fn scale(&self) -> f32 {
        self.flow.styles.grid.scale()
    }

    pub fn own_style(&self) -> StyleRef<'a> {
        self.flow.style_of(self.node)
    }

    pub fn style(&self, child: usize) -> StyleRef<'a> {
        self.flow.style_of(self.node(child))
    }

    /// Whether a child has content of its own, as a text, and no children.
    pub fn has_content(&self, child: usize) -> bool {
        self.flow.nodes[self.node(child)].measured
    }

    /// Returns the styles of what is in a child.
    pub fn styles_inside(&self, child: usize) -> impl Iterator<Item = StyleRef<'a>> {
        self.flow.styles_inside(self.node(child))
    }

    /// Returns the size of a child in some room, from edge to edge. What the room leaves open is as the
    /// child says: its own size, its limits and its ratio. Its margins are no part of it.
    pub fn size(&mut self, child: usize, room: Room) -> [f32; 2] {
        let style = self.style(child);
        let own = style.narrow(room);
        let size = self.content_size(child, own);
        let clamped = style.clamp(size, own);
        if clamped[0] == size[0] {
            return clamped;
        }
        let width = Extent::Exact(clamped[0]);
        let size = self.content_size(child, Room { width, ..own });
        style.clamp(size, Room { width, ..own })
    }

    /// Returns the size of a child for what is in it, whatever it says of its own. For rules that
    /// read that from its style.
    pub fn content_size(&mut self, child: usize, room: Room) -> [f32; 2] {
        self.flow.size_in(self.node(child), room)
    }

    /// Returns how far the first line of text of a child is from its top, if it has one.
    pub fn baseline(&mut self, child: usize, room: Room, size: [f32; 2]) -> Option<f32> {
        self.flow.baseline_in(self.node(child), room, size)
    }

    /// Returns what the rules noted on a child.
    pub fn note(&self, child: usize) -> [f32; 4] {
        self.flow.arranged.notes[self.node(child)]
    }

    /// Keeps something for each child from `size` to `place`.
    pub fn set_note(&mut self, child: usize, note: [f32; 4]) {
        let node = self.node(child);
        self.flow.arranged.notes[node] = note;
    }

    /// Gives a child its place in the element and its size: left, top, width and height.
    pub fn place(&mut self, child: usize, frame: [f32; 4]) {
        let [_, _, width, height] = frame;
        let room = Room {
            width: Extent::Exact(width),
            height: Extent::Exact(height),
            ..Room::FREE
        };
        self.place_in(child, room, frame);
    }

    /// Gives a child its place, laid out in a room where not all of its size is given. Fractions of
    /// a side are of nothing then, and what grows along it does not.
    pub fn place_in(&mut self, child: usize, room: Room, frame: [f32; 4]) {
        self.flow.arranged.kids[self.first + child].is_placed = true;
        self.flow.place_in(self.node(child), room, frame);
    }
}
