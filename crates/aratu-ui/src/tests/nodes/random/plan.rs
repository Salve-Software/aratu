//! What a tree is meant to be, which describes it at once.

use std::cell::RefCell;
use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;

use aratu_layout::{Align, Axis, Length, Side};
use aratu_scene::Rect;

use super::gates::that_goes;
use super::pictures::{SOURCES, drawing, source, told_state};
use super::sizes::told_size;
use crate::arrange::Arrange;
use crate::tests::arrange::masonry;
use crate::{
    Corners, Element, ElementRef, Fit, Gradient, HitTest, Insets, Material, NativeView, Rgba,
    Shadow, Spring, TextAlign, column, element_ref, image, list, native, rich, row, scroll, show,
    signal, span, text, text_input,
};

pub(super) const COLORS: [Rgba; 5] = [
    Rgba::rgb(255, 0, 0),
    Rgba::rgb(0, 160, 0),
    Rgba::rgb(0, 0, 255),
    Rgba::rgb(40, 40, 40),
    Rgba::new(250, 200, 0, 120),
];
pub(super) const WORDS: [&str; 5] = ["the crab", "goes", "sideways again and again", "", "á"];

// A position of zero at first is where the content starts, which is before it if there are bars.
const NEARLY_ZERO: f64 = 1e-9;

type Names = Vec<(u32, ElementRef)>;

thread_local! {
    static IN_TWO_COLUMNS: Rc<dyn Arrange> = masonry(2);
    static NAMES: RefCell<Option<Names>> = const { RefCell::new(None) };
}

// From here on what is described at once in this thread is known by its number.
pub(super) fn begin_names() {
    NAMES.set(Some(Vec::new()));
}

pub(super) fn known_names() -> Names {
    NAMES.with_borrow(|names| names.clone().unwrap_or_default())
}

fn name(id: u32, element: Element) -> Element {
    NAMES.with_borrow_mut(|names| match names {
        Some(names) => {
            let shown = element_ref();
            names.push((id, shown));
            element.reference(shown)
        }
        None => element,
    })
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Kind {
    Row,
    Column,
    Scroll,
    Picture,
    Canvas,
    Text,
    List,
    Field,
    Hosted,
    Region,
    Gate,
}

#[derive(Clone, PartialEq)]
pub(super) struct Look {
    pub(super) size: [Option<f32>; 2],
    pub(super) grow: f32,
    pub(super) padding: Length,
    pub(super) margin: Length,
    pub(super) gap: Length,
    pub(super) is_reversed: bool,
    pub(super) is_hidden: bool,
    pub(super) align: Align,
    pub(super) is_arranged: bool,
    pub(super) place: Option<[f32; 2]>,
    pub(super) is_relative: bool,
    pub(super) words: usize,
    pub(super) ink: usize,
    pub(super) tint: Option<usize>,
    pub(super) background: Option<usize>,
    pub(super) border: (f32, usize),
    pub(super) radius: f32,
    pub(super) last_corner: Option<f32>,
    pub(super) is_raised: bool,
    pub(super) is_shaded: bool,
    pub(super) is_cut: bool,
    pub(super) is_tapped: bool,
    pub(super) is_loud: bool,
    pub(super) fit: usize,
    pub(super) source: usize,
    pub(super) lines: Lines,
    pub(super) has_own_ink: bool,
    pub(super) bars: f32,
    pub(super) is_sideways: bool,
    pub(super) goes_both_ways: bool,
    pub(super) scrolled: Option<[f64; 2]>,
    pub(super) is_glass: bool,
    pub(super) clips: bool,
    pub(super) spring: Option<Way>,
    pub(super) is_disabled: bool,
    pub(super) finds: HitTest,
    pub(super) tells_size: bool,
    pub(super) is_mirrored: Option<bool>,
    pub(super) keeps_a_box: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Lines {
    AsTheFont,
    Low,
    AtTheEnd,
    InTheMiddle,
    WithALink,
}

// What springs to where it goes: from its place before, or from that of another with its key.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Way {
    Own,
    Shared(u8),
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Stance {
    pub(super) offset: [f32; 2],
    pub(super) opacity: f32,
    pub(super) scale: [f32; 2],
    pub(super) radians: f32,
}

#[derive(Clone, PartialEq)]
pub(super) struct Plan {
    pub(super) id: u32,
    pub(super) kind: Kind,
    pub(super) look: Look,
    pub(super) stance: Option<Stance>,
    pub(super) is_open: bool,
    pub(super) way: usize,
    pub(super) mask: Option<Box<Self>>,
    pub(super) children: Vec<Self>,
}

impl fmt::Debug for Look {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [width, height] = self.size;
        write!(to, "{width:?} x {height:?} grow {}", self.grow)?;
        write!(to, " pad {:?} gap {:?}", self.padding, self.gap)?;
        write!(to, " apart {:?}", self.margin)?;
        write!(to, " {:?} at {:?}", self.align, self.place)?;
        write!(to, " fill {:?} line {:?}", self.background, self.border)?;
        write!(to, " round {} {:?}", self.radius, self.last_corner)?;
        write!(to, " tint {:?}", self.tint)?;
        write!(to, " bars {} scrolled {:?}", self.bars, self.scrolled)?;
        write!(to, " source {} words {}", self.source, self.words)?;
        if let Some(way) = self.spring {
            write!(to, " springs {way:?}")?;
        }
        if self.lines != Lines::AsTheFont {
            write!(to, " lines {:?}", self.lines)?;
        }
        let marks = [
            (self.is_reversed, " reversed"),
            (self.is_hidden, " hidden"),
            (self.is_arranged, " arranged"),
            (self.is_relative, " relative"),
            (self.is_raised, " raised"),
            (self.is_shaded, " shaded"),
            (self.is_cut, " cut"),
            (self.is_tapped, " tapped"),
            (self.is_loud, " loud"),
            (self.fit > 0, " with room around it"),
            (!self.has_own_ink, " in the usual ink"),
            (self.is_sideways, " sideways"),
            (self.goes_both_ways, " both ways"),
            (self.is_glass, " glass"),
            (self.clips, " clips"),
            (self.is_disabled, " disabled"),
            (self.finds == HitTest::Listeners, " found if it hears"),
            (self.finds == HitTest::Nothing, " not found"),
            (self.tells_size, " tells its size"),
            (self.is_mirrored == Some(true), " right to left"),
            (self.is_mirrored == Some(false), " left to right"),
            (self.keeps_a_box, " with a box that shows nothing"),
        ];
        let mut marks = marks.iter().filter(|(is_on, _)| *is_on);
        marks.try_for_each(|(_, mark)| to.write_str(mark))
    }
}

impl fmt::Debug for Stance {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(to, "moved {:?} faded {}", self.offset, self.opacity)?;
        write!(to, " scaled {:?} turned {}", self.scale, self.radians)
    }
}

impl fmt::Debug for Plan {
    fn fmt(&self, to: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(to, "{} {:?} {:?}", self.id, self.kind, self.look)?;
        if let Some(stance) = self.stance {
            write!(to, " {stance:?}")?;
        }
        if self.kind == Kind::Gate {
            write!(to, " open {} way {}", self.is_open, self.way)?;
        }
        let mut write_inside = |name: &str, inside: &Self| {
            let inside = format!("{inside:?}").replace('\n', "\n  ");
            write!(to, "\n  {name}{inside}")
        };
        if let Some(mask) = &self.mask {
            write_inside("mask ", mask)?;
        }
        (self.children.iter()).try_for_each(|child| write_inside("", child))
    }
}

impl Kind {
    pub(super) fn may_become(self) -> &'static [Self] {
        match self {
            Self::Row | Self::Column | Self::Scroll | Self::Picture => {
                &[Self::Row, Self::Column, Self::Scroll, Self::Picture]
            }
            Self::Canvas => &[Self::Canvas, Self::Row, Self::Picture],
            Self::Hosted => &[Self::Hosted, Self::Row, Self::Scroll],
            Self::Text => &[Self::Text],
            Self::List => &[Self::List],
            Self::Field => &[Self::Field],
            Self::Region => &[Self::Region],
            Self::Gate => &[Self::Gate],
        }
    }

    pub(super) fn takes_children(self) -> bool {
        matches!(
            self,
            Self::Row | Self::Column | Self::Scroll | Self::Picture | Self::Canvas
        )
    }

    pub(super) fn takes_a_mask(self) -> bool {
        !matches!(self, Self::Text | Self::Field)
    }
}

impl Look {
    fn arrange(&self, element: Element) -> Element {
        if self.is_arranged {
            element.arrange(IN_TWO_COLUMNS.with(Rc::clone))
        } else {
            element
        }
    }

    fn scroll(&self, element: Element) -> Element {
        let bars = Insets {
            top: self.bars,
            bottom: self.bars / 2.0,
            left: self.bars / 3.0,
            right: 0.0,
        };
        let element = element.content_insets(bars);
        let Some(places) = self.scrolled else {
            return element;
        };
        let [across, down] = places.map(|at| signal(if at == 0.0 { NEARLY_ZERO } else { at }));
        let is_sideways = (element.scroll.as_ref()).is_some_and(|it| it.axis == Axis::Horizontal);
        if is_sideways {
            element.position(across).position_across(down)
        } else {
            element.position(down).position_across(across)
        }
    }

    fn may_cover(&self) -> bool {
        let is_pulled = matches!(self.margin, Length::Points(margin) if margin < 0.0);
        self.place.is_some() || is_pulled
    }

    pub(super) fn lay_out(&self, mut element: Element) -> Element {
        if let Some(width) = self.size[0] {
            element = element.width(width);
        }
        if let Some(height) = self.size[1] {
            element = element.height(height);
        }
        if let Some([left, top]) = self.place {
            element = element.absolute().left(left).top(top);
        }
        if self.is_relative {
            element = element.relative();
        }
        let paddings = Side::PADDINGS.map(|side| (side, self.padding));
        let margins = Side::MARGINS.map(|side| (side, self.margin));
        for (side, length) in paddings.into_iter().chain(margins) {
            element = element.length(side, length);
        }
        for side in Side::GAPS {
            element = element.length(side, self.gap);
        }
        if self.is_reversed {
            element = element.reverse();
        }
        if self.is_hidden {
            element = element.hidden(true);
        }
        element.grow(self.grow).align(self.align)
    }
}

impl Stance {
    pub(super) const AT_REST: Self = Self {
        offset: [0.0, 0.0],
        opacity: 1.0,
        scale: [1.0, 1.0],
        radians: 0.0,
    };

    fn hold(self, element: Element) -> Element {
        let element = element.offset(self.offset).opacity(self.opacity);
        if (self.scale, self.radians) == ([1.0, 1.0], 0.0) {
            return element;
        }
        let [wider, taller] = self.scale;
        let element = if wider == taller {
            element.scale(wider)
        } else {
            element.scale_axes(self.scale)
        };
        element.rotation(self.radians)
    }
}

pub(super) fn notch(color: impl Fn() -> Rgba + 'static) -> Element {
    row().size(3.0, 3.0).background(color)
}

impl Plan {
    pub(super) fn bare(&self) -> Element {
        match self.kind {
            Kind::Row => self.look.arrange(row()),
            Kind::Column => self.look.arrange(column()),
            Kind::Scroll => {
                let mut scroll = scroll().height(60.0);
                if self.look.is_sideways {
                    scroll = scroll.horizontal();
                }
                if self.look.goes_both_ways {
                    scroll = scroll.both_ways();
                }
                self.look.arrange(self.look.scroll(scroll))
            }
            Kind::Picture => {
                let picture = image(source(self.look.source));
                let fit = [Fit::Cover, Fit::Contain, Fit::Center][self.look.fit];
                let picture = picture.fit(fit).size(60.0, 50.0);
                let shadow = Shadow {
                    color: COLORS[self.look.ink],
                    blur: 6.0,
                    ..Shadow::default()
                };
                let picture = match self.look.words % 3 {
                    0 => picture.drop_shadow(shadow).drop_shadow(shadow),
                    1 => picture.drop_shadow(shadow),
                    _ => picture,
                };
                match self.look.tint {
                    Some(color) => picture.tint(COLORS[color]),
                    None => picture,
                }
            }
            Kind::Canvas => drawing(self.look.words, self.look.ink).size(60.0, 30.0),
            Kind::Text => {
                let content = WORDS[self.look.words];
                let words = text(content);
                let words = match self.look.lines {
                    Lines::AsTheFont => words,
                    Lines::WithALink => {
                        let link = span(" and on").underline().on_tap(|| {});
                        rich([span(content).strike(), link])
                    }
                    Lines::Low => words.line_height(7.0),
                    Lines::AtTheEnd => words.text_align(TextAlign::End),
                    Lines::InTheMiddle => words
                        .letter_spacing(2.0)
                        .text_align(TextAlign::Center)
                        .text_align_vertical(TextAlign::Center),
                };
                if self.look.has_own_ink {
                    words.color(COLORS[self.look.ink])
                } else {
                    words
                }
            }
            Kind::List => {
                let has_pictures = self.look.source > 2;
                let rows = list(9, 14.0, move |at| {
                    let words = move || format!("row {}", at.get());
                    let line = text(words).font_size(9.0).max_lines(1);
                    if has_pictures {
                        let picture = image(move || source(at.get() % SOURCES));
                        row().child(picture.size(14.0, 14.0)).child(line)
                    } else {
                        line.background(COLORS[1])
                    }
                });
                self.look.scroll(rows.size(50.0, 40.0))
            }
            Kind::Field => text_input(signal("a field".into())).width(80.0),
            Kind::Hosted => native(NativeView::default()).size(12.0, 10.0),
            Kind::Gate => show(|| false, row),
            Kind::Region => show(
                || true,
                || {
                    let badge = row().absolute().left(2.0).top(2.0).size(5.0, 5.0);
                    let mark = row().size(9.0, 11.0).background(COLORS[2]);
                    mark.child(badge.background(COLORS[0]))
                },
            ),
        }
    }

    pub(super) fn alone(&self) -> Element {
        self.dress(self.bare())
    }

    pub(super) fn dress(&self, bare: Element) -> Element {
        let Look {
            background,
            border: (width, color),
            radius,
            last_corner,
            is_raised,
            is_shaded,
            is_cut,
            is_tapped,
            is_loud,
            is_glass,
            clips,
            spring,
            is_disabled,
            finds,
            tells_size,
            is_mirrored,
            keeps_a_box,
            ..
        } = self.look;
        let mut element = self.look.lay_out(bare);
        if is_shaded {
            element = element.gradient(Gradient::new([COLORS[0], COLORS[2], COLORS[1]]));
        } else if let Some(color) = background {
            element = element.background(COLORS[color]);
        } else if keeps_a_box {
            element = element.background(Rgba::TRANSPARENT);
        }
        if width > 0.0 {
            element = element.border(width, COLORS[color]);
        }
        if is_raised {
            let edges = Insets {
                bottom: 1.0,
                ..Insets::default()
            };
            let shadow = Shadow {
                offset: [0.0, 2.0],
                blur: 4.0,
                color: COLORS[3],
                ..Shadow::default()
            };
            let shaded = element.shadow(shadow).inner_shadow(shadow).shadow(shadow);
            element = shaded.border_edges(edges, COLORS[2]);
        }
        if is_cut {
            element = element.corners(Corners::TOP);
        }
        if is_tapped {
            element = element.on_tap(|| {});
        }
        if is_loud && matches!(self.kind, Kind::Text | Kind::Field) {
            element = element.font_size(21.0).max_lines(1).max_text_scale(1.2);
        }
        if clips {
            element = element.clip();
        }
        if is_glass && !matches!(self.kind, Kind::Picture | Kind::Canvas | Kind::Hosted) {
            element = element.material(Material::GLASS);
        }
        if is_disabled {
            element = element.disabled(true);
        }
        if self.is_a_file() {
            element = element.image_state(told_state(self.id));
        }
        if finds != HitTest::Boxes {
            element = element.hit_test(finds);
        }
        element = match is_mirrored {
            Some(true) => element.right_to_left(),
            Some(false) => element.left_to_right(),
            None => element,
        };
        if tells_size {
            element = element.measure(told_size(self.id));
        }
        let mut element = element.radius(radius);
        if let Some(radius) = last_corner {
            element = element.corner_radius(Corners::BOTTOM_RIGHT, radius);
        }
        let element = match spring {
            Some(Way::Own) => element.animate_layout(Spring::default()),
            Some(Way::Shared(key)) => element.shared_element(move || key, Spring::default()),
            None => element,
        };
        match self.stance {
            Some(stance) => stance.hold(element),
            None => element,
        }
    }

    pub(super) fn element(&self) -> Element {
        let children = self.children.clone();
        let fill = move |all| {
            let add = |all: Element, child: &Self| all.child(child.element());
            children.iter().fold(all, add)
        };
        let masked = |element: Element| match &self.mask {
            Some(mask) => element.mask(mask.element()),
            None => element,
        };
        if self.kind != Kind::Gate {
            let is_masked_first = self.id.is_multiple_of(2);
            let alone = name(self.id, self.alone());
            return if is_masked_first {
                fill(masked(alone))
            } else {
                masked(fill(alone))
            };
        }
        let (is_open, way) = (self.is_open, self.way);
        let content = move || that_goes(fill(column().child(notch(|| COLORS[3]))), way);
        let gate = self.dress(show(move || is_open, content));
        masked(name(self.id, gate))
    }

    pub(super) fn may_be_copied(&self) -> bool {
        let kinds = [
            Kind::Row,
            Kind::Column,
            Kind::Scroll,
            Kind::Picture,
            Kind::Text,
        ];
        let mut all = self.all().into_iter();
        all.all(|it| {
            let is_shared = matches!(it.look.spring, Some(Way::Shared(_)));
            let hears = it.look.is_tapped || it.look.lines == Lines::WithALink;
            let tells = it.look.tells_size || it.look.source > 1;
            let is_plain = !(hears || tells || is_shared || it.look.is_disabled);
            kinds.contains(&it.kind) && is_plain && it.mask.is_none()
        })
    }

    pub(super) fn springs(&self) -> bool {
        self.all().iter().any(|it| it.look.spring.is_some())
    }

    pub(super) fn is_a_file(&self) -> bool {
        self.kind == Kind::Picture && self.look.source > 1
    }

    // The clip of that is the box around it, and what is out of sight of it may be in that box.
    pub(super) fn turns_what_scrolls(&self) -> bool {
        let is_turned = |it: &&Self| it.stance.is_some_and(|stance| stance.radians != 0.0);
        let clips = |it: &&Self| {
            let scrolls = matches!(it.kind, Kind::Scroll | Kind::List | Kind::Field);
            scrolls || it.look.clips || it.mask.is_some()
        };
        let turned = self.all().into_iter().filter(is_turned);
        turned.flat_map(Self::all).any(|it| clips(&it))
    }

    pub(super) fn all(&self) -> Vec<&Self> {
        let inside = self.mask.as_deref().into_iter().chain(&self.children);
        std::iter::once(self)
            .chain(inside.flat_map(Self::all))
            .collect()
    }

    fn inside(&mut self) -> impl Iterator<Item = &mut Self> {
        let mask = self.mask.as_deref_mut();
        mask.into_iter().chain(&mut self.children)
    }

    pub(super) fn with_id(&mut self, id: u32) -> Option<&mut Self> {
        if self.id == id {
            return Some(self);
        }
        self.inside().find_map(|it| it.with_id(id))
    }

    pub(super) fn after(&self, id: u32) -> Option<u32> {
        let place = |it: &&Self| it.children.iter().position(|child| child.id == id);
        let holder = self.all().into_iter().find(|it| place(it).is_some())?;
        let next = holder.children.get(place(&holder)? + 1);
        next.map(|next| next.id)
    }

    pub(super) fn take(&mut self, id: u32) -> Option<Self> {
        let at = self.children.iter().position(|child| child.id == id);
        if let Some(at) = at {
            return Some(self.children.remove(at));
        }
        let mask = self.mask.take_if(|mask| mask.id == id);
        let mask = mask.map(|mask| *mask);
        mask.or_else(|| self.inside().find_map(|it| it.take(id)))
    }

    pub(super) fn ids(&self) -> Vec<u32> {
        self.all().into_iter().map(|it| it.id).collect()
    }

    pub(super) fn for_each(&mut self, act: &mut impl FnMut(&mut Self)) {
        act(self);
        self.inside().for_each(|it| it.for_each(act));
    }

    fn has_box(&self) -> bool {
        let has_look = self.look.background.is_some() || self.look.border.0 > 0.0;
        let is_hit = self.look.is_tapped || self.look.keeps_a_box;
        has_look || is_hit || self.look.is_raised || self.look.is_shaded
    }

    // Where it paints, and where what floats in it does. `None` if the order of what is painted
    // may depend on that in which it came.
    pub(super) fn extent(&self, frames: &HashMap<u32, Rect>) -> Option<(Rect, Vec<Rect>)> {
        let around = |rect: Rect| {
            let is_field = self.kind == Kind::Field;
            let spread = if self.look.is_raised || is_field {
                20.0
            } else {
                0.0
            };
            let [x, y] = [rect.x, rect.y].map(|side| side - spread);
            Rect::new(x, y, rect.w + 2.0 * spread, rect.h + 2.0 * spread)
        };
        if self.stance.is_some_and(|stance| stance.radians != 0.0) {
            return None;
        }
        if let Some(mask) = &self.mask {
            mask.extent(frames)?;
        }
        let mut whole = around(frames[&self.id]);
        let (mut beside, mut floating): (Vec<Rect>, _) = (Vec::new(), Vec::new());
        let mut has_covers = false;
        let is_shut = self.kind == Kind::Gate && !self.is_open;
        for child in self.children.iter().filter(|_| !is_shut) {
            let (rect, over) = child.extent(frames)?;
            floating.extend(over);
            let is_raised = has_covers && child.look.is_relative;
            has_covers |= child.look.may_cover();
            let is_picture = matches!(self.kind, Kind::Picture | Kind::Canvas);
            let is_on_picture = is_picture && child.has_box();
            if child.look.place.is_some() || is_raised || is_on_picture {
                floating.push(rect);
                continue;
            }
            if is_picture {
                return None;
            }
            if beside
                .iter()
                .any(|other| other.intersection(rect).is_some())
            {
                return None;
            }
            beside.push(rect);
            whole = whole.union(rect);
        }
        let is_apart = self.stance.is_some() || self.mask.is_some() || self.way > 0;
        if is_apart || self.kind == Kind::Scroll || self.look.clips {
            whole = floating.drain(..).fold(whole, Rect::union);
        }
        Some((whole, floating))
    }
}
