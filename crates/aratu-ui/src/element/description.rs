//! What is said of an element. It has 352 bytes, which each property that is set would copy, so it
//! stays in a box, and the box goes to the next element once what is in it was read.

use std::cell::RefCell;

use aratu_layout::{Axis, Style};
use aratu_scene::{Radii, Rgba};

use super::access::AccessSpec;
use super::content::Content;
use super::decoration::DecorationSpec;
use super::edges::Edges;
use super::fields::FieldSpec;
use super::handlers::Handlers;
use super::layout::RareLayout;
use super::lists::{EachSpec, ScrollSpec, ShowSpec};
use super::media::Media;
use super::motion::MotionSpec;
use super::props::Prop;
use super::source::Source;
use super::texts::TextSpec;
use crate::host::drafts::Children;

const MOST_SPARE: usize = 16;

thread_local! {
    #[expect(clippy::vec_box, reason = "a box goes to the next element as it is")]
    static SPARE: RefCell<Vec<Box<Description>>> = const { RefCell::new(Vec::new()) };
}

pub struct Description {
    pub(crate) layout: Style,
    pub(crate) rare_layout: Option<Box<RareLayout>>,
    pub(crate) background: Option<Prop<Rgba>>,
    pub(crate) radii: Radii,
    pub(crate) border: (f32, Prop<Rgba>),
    pub(crate) text: Option<TextSpec>,
    pub(crate) floats: bool,
    pub(crate) is_over_app: bool,
    pub(crate) decoration: Option<Box<DecorationSpec>>,
    pub(crate) handlers: Option<Box<Handlers>>,
    pub(crate) motion: Option<Box<MotionSpec>>,
    pub(crate) access: Option<Box<AccessSpec>>,
    pub(crate) field: Option<Box<FieldSpec>>,
    pub(crate) media: Option<Box<Media>>,
    pub(crate) scroll: Option<Box<ScrollSpec>>,
    pub(crate) show: Option<Box<ShowSpec>>,
    pub(crate) each: Option<EachSpec>,
    pub(crate) children: Children,
    pub(crate) inside: Content,
    pub(crate) has_restless_child: bool,
    pub(crate) has_floating_child: bool,
    pub(crate) may_raise_children: bool,
    pub(crate) edges: Edges,
    pub(crate) source: Source,
}

impl Description {
    fn new(direction: Axis, source: Source) -> Self {
        Self {
            layout: Style::new(direction),
            rare_layout: None,
            background: None,
            radii: Radii::NONE,
            border: (0.0, Prop::Fixed(Rgba::TRANSPARENT)),
            text: None,
            floats: false,
            is_over_app: false,
            decoration: None,
            handlers: None,
            motion: None,
            access: None,
            field: None,
            media: None,
            scroll: None,
            show: None,
            each: None,
            children: Children::default(),
            inside: Content::default(),
            has_restless_child: false,
            has_floating_child: false,
            may_raise_children: false,
            edges: Edges::default(),
            source,
        }
    }

    pub(super) fn in_box(direction: Axis, source: Source) -> Box<Self> {
        let Some(mut spare) = SPARE.with_borrow_mut(Vec::pop) else {
            return Box::new(Self::new(direction, source));
        };
        spare.begin_again(direction, source);
        spare
    }

    // The rest of it was taken when it was read.
    fn begin_again(&mut self, direction: Axis, source: Source) {
        self.layout = Style::new(direction);
        self.radii = Radii::NONE;
        self.floats = false;
        self.is_over_app = false;
        self.inside = Content::default();
        self.has_restless_child = false;
        self.has_floating_child = false;
        self.may_raise_children = false;
        self.edges = Edges::default();
        self.source = source;
    }

    pub(super) fn keep_spare(self: Box<Self>) {
        debug_assert!(self.was_read(), "what is left would go to another element");
        SPARE.with_borrow_mut(|spare| {
            if spare.len() < MOST_SPARE {
                spare.push(self);
            }
        });
    }

    fn was_read(&self) -> bool {
        let is_left = [
            self.rare_layout.is_some(),
            self.background.is_some(),
            self.border.0 > 0.0 || matches!(self.border.1, Prop::Reactive(_)),
            self.text.is_some(),
            self.decoration.is_some(),
            self.handlers.is_some(),
            self.motion.is_some(),
            self.access.is_some(),
            self.field.is_some(),
            self.media.is_some(),
            self.scroll.is_some(),
            self.show.is_some(),
            self.each.is_some(),
            !self.children.is_empty(),
        ];
        !is_left.contains(&true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Shadow, column, row, text};

    #[test]
    fn a_box_goes_to_the_next_element_with_nothing_of_the_one_before() {
        let shadow = Shadow {
            color: Rgba::BLACK,
            blur: 4.0,
            offset: [0.0, 1.0],
            spread: 0.0,
        };
        let dressed = row().size(9.0, 9.0).padding(3.0).radius(4.0);
        let dressed = dressed.background(Rgba::WHITE).border(1.0, || Rgba::BLACK);
        let dressed = dressed.shadow(shadow).opacity(0.5).on_tap(|| {}).absolute();
        let dressed = dressed.child(text("Aratu")).edge_to_edge();
        let used: *const Description = &raw const *dressed;
        drop(column().child(dressed));

        let next = row();
        assert!(std::ptr::eq(used, &raw const *next), "it is used again");
        let new = Description::new(Axis::Horizontal, next.source);
        assert!(next.was_read() && next.layout == new.layout && next.radii == new.radii);
        assert_eq!(next.edges, new.edges);
        let told = |it: &Description| (it.floats, it.is_over_app, it.has_restless_child);
        assert_eq!(told(&next), told(&new));
        let inside = |it: &Description| (it.inside.paints, it.inside.has_layers, it.inside.moves);
        assert_eq!(inside(&next), inside(&new));
    }
}
