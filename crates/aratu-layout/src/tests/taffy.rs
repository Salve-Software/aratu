//! The same trees laid out by taffy, and where the two are not to agree.

use taffy::prelude::{
    AlignItems, AvailableSpace, Display, FlexDirection, FlexWrap, FromLength, FromPercent,
    JustifyContent, LengthPercentage, LengthPercentageAuto, Position, Rect, Size, TaffyAuto,
    TaffyTree, length, percent,
};
use taffy::style::Overflow;

use super::plans::Plan;
use super::{LINE, broken, longest, places};
use crate::{Align, Axis, Justify, Length, Side, Style};

/// What is known of the box above one: whether its width is given, and whether anything shrinks.
#[derive(Clone, Copy)]
struct Above<'a> {
    style: &'a Style,
    known: bool,
    bends: bool,
}

fn theirs(style: &Style) -> taffy::Style {
    let limits = |across, down| Size {
        width: asked(style.length(across)),
        height: asked(style.length(down)),
    };
    let inset = |side| asked::<LengthPercentageAuto>(style.length(side));
    let align = |align| match align {
        Align::Stretch => AlignItems::STRETCH,
        Align::Start => AlignItems::FLEX_START,
        Align::Center => AlignItems::CENTER,
        Align::End => AlignItems::FLEX_END,
        Align::Baseline => AlignItems::BASELINE,
    };
    let [left, top, right, bottom] = style.padding.map(LengthPercentage::length);
    let mut overflow = taffy::Point {
        x: Overflow::Visible,
        y: Overflow::Visible,
    };
    match style.scrolls {
        Some(Axis::Across) => overflow.x = Overflow::Scroll,
        Some(Axis::Down) => overflow.y = Overflow::Scroll,
        None => {}
    }
    taffy::Style {
        display: if style.hidden {
            Display::None
        } else {
            Display::Flex
        },
        position: if style.absolute {
            Position::Absolute
        } else {
            Position::Relative
        },
        flex_direction: match style.direction {
            Axis::Across => FlexDirection::Row,
            Axis::Down => FlexDirection::Column,
        },
        flex_wrap: if style.wraps {
            FlexWrap::Wrap
        } else {
            FlexWrap::NoWrap
        },
        overflow,
        size: Size {
            width: asked(style.length(Side::Width)),
            height: asked(style.length(Side::Height)),
        },
        min_size: limits(Side::LeastWidth, Side::LeastHeight),
        max_size: limits(Side::MostWidth, Side::MostHeight),
        inset: Rect {
            left: inset(Side::Left),
            top: inset(Side::Top),
            right: inset(Side::Right),
            bottom: inset(Side::Bottom),
        },
        margin: match style.margin_auto {
            true => Rect::auto(),
            false => Rect::zero(),
        },
        padding: Rect {
            left,
            right,
            top,
            bottom,
        },
        gap: Size::length(style.gap),
        flex_basis: asked(style.length(Side::Basis)),
        flex_grow: style.grow,
        flex_shrink: style.shrink,
        aspect_ratio: (style.ratio > 0.0).then_some(style.ratio),
        align_items: align(style.align),
        align_self: style.align_self.map(align),
        justify_content: match style.justify {
            Justify::Start => JustifyContent::FLEX_START,
            Justify::Center => JustifyContent::CENTER,
            Justify::End => JustifyContent::FLEX_END,
            Justify::Between => JustifyContent::SPACE_BETWEEN,
            Justify::Around => JustifyContent::SPACE_AROUND,
            Justify::Evenly => JustifyContent::SPACE_EVENLY,
        },
        ..taffy::Style::default()
    }
}

pub(super) fn asked<T: TaffyAuto + FromLength + FromPercent>(asked: Length) -> T {
    match asked {
        Length::Auto => T::AUTO,
        Length::Points(points) => length(points),
        Length::Part(part) => percent(part),
    }
}

fn transplant(plan: &Plan, tree: &mut TaffyTree<Vec<f32>>, all: &mut Vec<taffy::NodeId>) {
    let style = theirs(&plan.style);
    let node = match plan.words.is_empty() {
        true => tree.new_leaf(style),
        false => tree.new_leaf_with_context(style, plan.words.clone()),
    };
    let node = node.expect("a leaf");
    all.push(node);
    for child in &plan.children {
        let at = all.len();
        transplant(child, tree, all);
        tree.add_child(node, all[at]).expect("a child");
    }
}

fn their_places(plan: &Plan, window: [f32; 2]) -> Vec<[f32; 4]> {
    let mut tree = TaffyTree::new();
    tree.disable_rounding();
    let mut all = Vec::new();
    transplant(plan, &mut tree, &mut all);
    let space = Size {
        width: AvailableSpace::Definite(window[0]),
        height: AvailableSpace::Definite(window[1]),
    };
    tree.compute_layout_with_measure(all[0], space, |input, _, words, style| {
        let mut output = taffy::compute_leaf_layout(
            input,
            style,
            |_, _| 0.0,
            |known, available| {
                let Some(words) = &words else {
                    return Size::ZERO;
                };
                let room = match available.width {
                    AvailableSpace::Definite(width) if known.width.is_some() => width,
                    AvailableSpace::Definite(width) => width.max(longest(words)),
                    AvailableSpace::MinContent => longest(words),
                    AvailableSpace::MaxContent => f32::INFINITY,
                };
                let (widest, lines) = broken(words, room);
                Size {
                    width: widest.ceil(),
                    height: LINE * lines as f32,
                }
            },
        );
        if words.is_some() {
            let top = style.padding.top.into_raw().value();
            output.baselines = taffy::Baselines::from_first(Some(top + LINE * 0.75));
        }
        output
    })
    .expect("a tree");
    all.iter()
        .map(|node| {
            let layout = tree.unrounded_layout(*node);
            let (at, size) = (layout.location, layout.size);
            [at.x, at.y, size.width, size.height]
        })
        .collect()
}

fn bends(plan: &Plan) -> bool {
    plan.style.shrink > 0.0 || plan.children.iter().any(bends)
}

/// Whether taffy follows its own rules in a plan, where some sizes are known only at the end.
fn is_fair(plan: &Plan, above: Above) -> bool {
    let style = &plan.style;
    let row = above.style.direction == Axis::Across;
    let is_part = |side| matches!(style.length(side), Length::Part(_));
    let is_set = |side| style.length(side) != Length::Auto;
    let widths = [Side::Width, Side::LeastWidth, Side::MostWidth];
    let along = match row {
        true => [Side::Width, Side::LeastWidth, Side::MostWidth],
        false => [Side::Height, Side::LeastHeight, Side::MostHeight],
    };
    let has_vague_limit = is_part(Side::LeastHeight) || is_part(Side::MostHeight);
    let has_vague_width = !above.known && widths.into_iter().any(is_part);
    let is_over = match (style.length(Side::Height), style.length(Side::MostHeight)) {
        (Length::Points(height), Length::Points(most)) => height > most,
        _ => false,
    };
    let is_uncapped = row && !above.known && is_set(Side::MostWidth) || !row && is_over;
    let is_clamped_early =
        above.bends && !is_set(along[0]) && along[1..].iter().any(|side| is_set(*side));
    let is_rigid = above.bends && row && !matches!(style.length(Side::Width), Length::Points(_));
    let known = match style.length(Side::Width) {
        Length::Auto => above.known && !row && !style.absolute && style.stretches(above.style, 0),
        Length::Points(_) => true,
        Length::Part(_) => above.known,
    };
    let is_padded_wrap = style.wraps && !known && style.pads()[0] > 0.0;
    let is_padded_scroll = above.bends && style.scrolls.is_some() && style.pads() != [0.0; 2];
    let is_vague_scroll = is_padded_scroll || style.scrolls == Some(Axis::Across) && !known;
    let below = Above {
        style,
        known,
        ..above
    };
    !(has_vague_limit || has_vague_width || is_uncapped || is_clamped_early || is_padded_wrap)
        && !(is_rigid && style.shrink == 0.0)
        && !is_vague_scroll
        && plan.children.iter().all(|child| is_fair(child, below))
}

/// Whether taffy made a box its rules do not explain: less than its padding, or past its parent.
fn is_odd(plan: &Plan, places: &mut impl Iterator<Item = [f32; 4]>) -> bool {
    let style = &plan.style;
    let [across, down] = style.pads();
    let [_, _, width, height] = places.next().expect("a place for each");
    let is_cut = width < across + longest(&plan.words) - 0.01 || height < down - 0.01;
    let mut is_odd = is_cut && !style.hidden;
    for child in &plan.children {
        let mut own = places.by_ref().peekable();
        let [x, _, wide, _] = *own.peek().expect("a place for each");
        let sticks_out = match child.style.absolute {
            true => x < -0.01 || x + wide > width + 0.01,
            false => style.direction == Axis::Down && wide > width - across + 0.01,
        };
        is_odd |= sticks_out | is_odd_in(child, &mut own);
    }
    is_odd
}

fn is_odd_in(plan: &Plan, places: &mut dyn Iterator<Item = [f32; 4]>) -> bool {
    is_odd(plan, &mut { places })
}

pub(super) fn are_near(some: &[[f32; 4]], others: &[[f32; 4]]) -> bool {
    let mut all = some.as_flattened().iter().zip(others.as_flattened());
    all.all(|(a, b)| (a - b).abs() < 0.05)
}

/// Whether taffy, in a plan where it follows its rules, lays the boxes out some other way.
pub(super) fn differ(plan: &Plan, window: [f32; 2]) -> bool {
    let mut plan = plan.clone();
    plan.style.set(Side::Width, Length::Part(1.0));
    plan.style.set(Side::Height, Length::Part(1.0));
    (plan.style.absolute, plan.style.hidden) = (false, false);
    let above = Above {
        style: &Style::new(Axis::Down),
        known: true,
        bends: bends(&plan),
    };
    if !is_fair(&plan, above) {
        return false;
    }
    let (ours, theirs) = (places(&plan, window), their_places(&plan, window));
    !are_near(&ours, &theirs) && !is_odd(&plan, &mut theirs.into_iter())
}
