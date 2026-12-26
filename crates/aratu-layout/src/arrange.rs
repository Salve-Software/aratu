//! Elements whose children are laid out by rules of their own, in the place of the ones of flexbox.

use std::num::NonZeroU32;

use crate::flow::Flow;
use crate::flow::arranged::Intent;
use crate::style::Axis;
use crate::style_ref::StyleRef;
use crate::tree::NONE;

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

/// A width and a height, in points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    pub width: f32,
    pub height: f32,
}

impl Size {
    pub fn new(width: f32, height: f32) -> Self {
        Self { width, height }
    }

    pub fn along(self, axis: Axis) -> f32 {
        match axis {
            Axis::Horizontal => self.width,
            Axis::Vertical => self.height,
        }
    }
}

impl From<[f32; 2]> for Size {
    fn from([width, height]: [f32; 2]) -> Self {
        Self { width, height }
    }
}

impl From<Size> for [f32; 2] {
    fn from(size: Size) -> Self {
        [size.width, size.height]
    }
}

/// The room for an element, from edge to edge.
#[derive(Clone, Copy)]
pub struct Room {
    width: f32,
    height: f32,
}

// `AtMost` no room at all is zero below zero, so this is the number next to that.
const LEAST: f32 = -f32::MIN_POSITIVE;

impl Extent {
    fn coded(self) -> f32 {
        match self {
            Self::Exact(size) => size.max(0.0),
            Self::AtMost(size) => -(size.max(0.0)),
            Self::Least => LEAST,
            Self::Free => f32::NEG_INFINITY,
        }
    }

    fn of_code(code: f32) -> Self {
        if code.is_sign_positive() {
            Self::Exact(code)
        } else if code == f32::NEG_INFINITY {
            Self::Free
        } else if code == LEAST {
            Self::Least
        } else {
            Self::AtMost(-code)
        }
    }
}

impl Room {
    /// As much as the content wants.
    pub const FREE: Self = Self {
        width: f32::NEG_INFINITY,
        height: f32::NEG_INFINITY,
    };

    pub fn new(width: Extent, height: Extent) -> Self {
        Self {
            width: width.coded(),
            height: height.coded(),
        }
    }

    /// Returns the room for an element with a width, which is as tall as its content.
    pub fn of_width(width: f32) -> Self {
        Self::new(Extent::Exact(width), Extent::Free)
    }

    pub fn width(self) -> Extent {
        Extent::of_code(self.width)
    }

    pub fn height(self) -> Extent {
        Extent::of_code(self.height)
    }

    /// Returns the width and the height, below zero where that is the most and not what is given.
    pub fn signed(self) -> [f32; 2] {
        [self.width, self.height]
    }

    /// Makes a room of what `signed` returns.
    pub fn of_signed([width, height]: [f32; 2]) -> Self {
        Self { width, height }
    }

    pub(crate) fn with_endless_height(self) -> Self {
        Self {
            height: f32::INFINITY,
            ..self
        }
    }

    pub(crate) fn has_given_height(self) -> bool {
        self.height.is_sign_positive()
    }
}

// `AtMost` nothing and `Exact` nothing are equal as numbers.
impl PartialEq for Room {
    fn eq(&self, other: &Self) -> bool {
        self.width.to_bits() == other.width.to_bits()
            && self.height.to_bits() == other.height.to_bits()
    }
}

impl std::fmt::Debug for Room {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut room = formatter.debug_struct("Room");
        room.field("width", &self.width());
        room.field("height", &self.height()).finish()
    }
}

/// Rules that lay out the children of an element. They are asked as often as it takes, and only what
/// they get may change what they say.
pub trait Arrange {
    /// Returns the size of the element in some room, from edge to edge. Where it is `AtMost` so much,
    /// it is not asked again for less, down to the size that it took: it has to be the same there.
    fn size(&self, room: Room, children: &mut Children<'_>) -> Size;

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

    /// Whether an element with a style is as wide whatever its height, so that its width can be asked
    /// for alone. It is given a height without end then.
    fn is_as_wide_at_any_height(&self, own: StyleRef<'_>) -> bool {
        let _ = own;
        false
    }

    /// Places the children of the element, which has the size that it took in that room, or leaves them
    /// out. The notes on them are the ones of `size` there.
    fn place(&self, room: Room, size: Size, children: &mut Children<'_>);

    /// Does both, `size` and `place` for what that returned, where it is less work at once.
    fn lay_out(&self, room: Room, children: &mut Children<'_>) -> Size {
        let size = self.size(room, children);
        self.place(room, size, children);
        size
    }

    /// Returns how far the first line of text is from the top of the element, if there is one.
    fn baseline(&self, room: Room, size: Size, children: &mut Children<'_>) -> Option<f32> {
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
    /// Something with rules by which it is wider or narrower for the height that it gets.
    pub has_width_by_height: bool,
    pub(crate) has_most_in_flexbox: bool,
}

/// A child of an element, for the rules that lay it out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Child(NonZeroU32);

impl Child {
    fn of(slot: u32) -> Option<Self> {
        NonZeroU32::new(slot.wrapping_add(1)).map(Self)
    }

    fn node(self) -> usize {
        self.0.get() as usize - 1
    }
}

/// The children of an element, without the hidden ones.
pub struct Children<'a> {
    pub(crate) flow: Flow<'a>,
    pub(crate) node: usize,
    pub(crate) intent: Intent,
}

impl<'a> Children<'a> {
    pub fn first(&self) -> Option<Child> {
        self.first_from(self.flow.nodes[self.node].first)
    }

    /// Returns the child that comes after another.
    pub fn after(&self, child: Child) -> Option<Child> {
        self.first_from(self.flow.nodes[child.node()].next)
    }

    /// Returns all of them, for rules that do not go from one to the next.
    pub fn all(&self) -> Vec<Child> {
        std::iter::successors(self.first(), |child| self.after(*child)).collect()
    }

    pub fn is_empty(&self) -> bool {
        self.first().is_none()
    }

    fn first_from(&self, mut next: u32) -> Option<Child> {
        while next != NONE {
            let node = &self.flow.nodes[next as usize];
            if !(node.covers || self.flow.styles.common(next as usize).hidden) {
                return Child::of(next);
            }
            next = node.next;
        }
        None
    }

    /// Returns how many pixels there are in a point.
    pub fn scale(&self) -> f32 {
        self.flow.styles.grid.scale()
    }

    pub fn own_style(&self) -> StyleRef<'a> {
        self.flow.styles.said_by(self.node)
    }

    pub fn style(&self, child: Child) -> StyleRef<'a> {
        self.flow.styles.said_by(child.node())
    }

    /// Makes points of the paddings that a child says as fractions of this width: nothing if it is NaN,
    /// for one that is not known. The child has them from then on, also to be measured and placed.
    pub fn resolve_padding(&mut self, child: Child, width: f32) {
        self.flow
            .resolve_padding(child.node(), width * self.flow.styles.grid.scale());
    }

    /// Makes points of the gaps that the element says as fractions of the width and the height in it.
    pub fn resolve_gaps(&mut self, inside: [f32; 2]) {
        let inside = inside.map(|side| side * self.scale());
        self.flow.resolve_gaps(self.node, inside);
    }

    /// Whether a child has content of its own, as a text, and no children.
    pub fn has_content(&self, child: Child) -> bool {
        self.flow.nodes[child.node()].measured
    }

    /// Returns the styles of what is in a child.
    pub fn styles_inside(&self, child: Child) -> impl Iterator<Item = StyleRef<'a>> {
        self.flow.styles_inside(child.node())
    }

    /// Returns the size of a child in some room, from edge to edge. What the room leaves open is as the
    /// child says: its own size, its limits and its ratio. Its margins are no part of it.
    pub fn size(&mut self, child: Child, room: Room) -> Size {
        self.size_in(child, room, [f32::NAN; 2])
    }

    /// Returns the size of a child as `size` does, with its fractions of a size, which is NaN where it
    /// is not known.
    pub fn size_in(&mut self, child: Child, room: Room, whole: [f32; 2]) -> Size {
        let style = self.style(child);
        let own = style.narrow(room, whole);
        let size = self.content_size(child, own);
        let clamped = style.clamp(size, own, whole);
        if clamped.width == size.width {
            return clamped;
        }
        let own = Room::new(Extent::Exact(clamped.width), own.height());
        let size = self.content_size(child, own);
        style.clamp(size, own, whole)
    }

    /// Returns the size of a child for what is in it, whatever it says of its own. For rules that
    /// read that from its style.
    pub fn content_size(&mut self, child: Child, room: Room) -> Size {
        self.flow.size_in(child.node(), room, Intent::Measure)
    }

    /// Returns the size of what a child with content of its own has in it, padding excluded, in the room
    /// that is left for that.
    pub fn measure(&mut self, child: Child, room: Room) -> Size {
        self.flow.measure(child.node(), room)
    }

    /// Returns how wide a child is, as `content_size` does, for rules that do not need its height.
    pub fn content_width(&mut self, child: Child, room: Room) -> f32 {
        self.flow.width_in(child.node(), room)
    }

    /// Returns the size of a child as `content_size` does, for a child that is likely to be placed in
    /// that room: what is in it is laid out at once.
    pub fn lay_out(&mut self, child: Child, room: Room) -> Size {
        self.flow.size_in(child.node(), room, self.intent)
    }

    /// Returns how far the first line of text of a child is from its top, if it has one.
    pub fn baseline(&mut self, child: Child, room: Room, size: Size) -> Option<f32> {
        self.flow.baseline_in(child.node(), room, size)
    }

    /// Returns what the rules noted on a child.
    pub fn note(&self, child: Child) -> [f32; 4] {
        self.flow.arranged.notes[child.node()]
    }

    /// Keeps something for each child from `size` to `place`.
    pub fn set_note(&mut self, child: Child, note: [f32; 4]) {
        self.flow.arranged.notes[child.node()] = note;
    }

    /// Gives a child its place in the element and its size: left, top, width and height.
    pub fn place(&mut self, child: Child, frame: [f32; 4]) {
        let [_, _, width, height] = frame;
        let room = Room::new(Extent::Exact(width), Extent::Exact(height));
        self.place_in(child, room, frame);
    }

    /// Gives a child its place, laid out in a room where not all of its size is given. Fractions of
    /// a side are of nothing then, and what grows along it does not.
    #[expect(clippy::inline_always, reason = "a frame goes in registers then")]
    #[inline(always)]
    pub fn place_in(&mut self, child: Child, room: Room, [x, y, width, height]: [f32; 4]) {
        (self.flow).place_in(child.node(), room, [x, y], [width, height]);
    }

    /// Has a child take no room, and show nothing, for one that does not fit.
    pub fn leave_out(&mut self, child: Child) {
        self.flow.leave_out(child.node());
    }
}
