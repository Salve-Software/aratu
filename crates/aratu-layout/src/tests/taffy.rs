//! The same trees laid out by taffy.

use taffy::prelude::{
    AlignItems, AvailableSpace, Display, FlexDirection, FlexWrap, FromLength, FromPercent,
    JustifyContent, LengthPercentage, LengthPercentageAuto, Position, Rect, Size, TaffyAuto,
    TaffyTree, length, percent,
};
use taffy::style::{CompactLength, Overflow};

use super::plans::Plan;
use super::{LINE, longest_word, places, wrap_words};
use crate::grid::Grid;
use crate::styles::Common;
use crate::tree::NONE;
use crate::{Align, Axis, Justify, Length, Scrolls, Side, Style};

const PIXELS_TOO_SMALL_TO_MATTER: f32 = 1024.0;

#[derive(Clone, Copy)]
struct ParentContext<'a> {
    style: &'a Style,
    known: bool,
    bends: bool,
}

fn taffy_style(style: &Style, around: &Style) -> taffy::Style {
    let limits = |across, down| Size {
        width: taffy_length(style.length(across)),
        height: taffy_length(style.length(down)),
    };
    let inset = |side| taffy_length::<LengthPercentageAuto>(style.length(side));
    let align = |align| match align {
        Align::Stretch => AlignItems::STRETCH,
        Align::Start => AlignItems::FLEX_START,
        Align::Center => AlignItems::CENTER,
        Align::End => AlignItems::FLEX_END,
        Align::Baseline => AlignItems::BASELINE,
    };
    let space = |side| match style.length(side) {
        Length::Fraction(part) => LengthPercentage::percent(part),
        Length::Points(points) => LengthPercentage::length(points),
        Length::Auto => LengthPercentage::length(0.0),
    };
    let [left, top, right, bottom] = Side::PADDINGS.map(space);
    let overflow = |axis: Axis| {
        if style.scrolls.goes_along(axis) {
            Overflow::Scroll
        } else {
            Overflow::Visible
        }
    };
    let overflow = taffy::Point {
        x: overflow(Axis::Horizontal),
        y: overflow(Axis::Vertical),
    };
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
        flex_direction: match (style.direction, style.reversed) {
            (Axis::Horizontal, false) => FlexDirection::Row,
            (Axis::Horizontal, true) => FlexDirection::RowReverse,
            (Axis::Vertical, false) => FlexDirection::Column,
            (Axis::Vertical, true) => FlexDirection::ColumnReverse,
        },
        flex_wrap: if style.wraps {
            FlexWrap::Wrap
        } else {
            FlexWrap::NoWrap
        },
        overflow,
        size: Size {
            width: taffy_length(style.length(Side::Width)),
            height: taffy_length(style.length(Side::Height)),
        },
        min_size: limits(Side::MinWidth, Side::MinHeight),
        max_size: limits(Side::MaxWidth, Side::MaxHeight),
        inset: Rect {
            left: inset(Side::Left),
            top: inset(Side::Top),
            right: inset(Side::Right),
            bottom: inset(Side::Bottom),
        },
        margin: Rect {
            left: inset(Side::MarginLeft),
            top: inset(Side::MarginTop),
            right: inset(Side::MarginRight),
            bottom: inset(Side::MarginBottom),
        },
        padding: Rect {
            left,
            right,
            top,
            bottom,
        },
        gap: Size {
            width: space(Side::ColumnGap),
            height: space(Side::RowGap),
        },
        flex_basis: taffy_length(style.length(Side::Basis)),
        flex_grow: style.grow,
        flex_shrink: shrink_in(around, style),
        aspect_ratio: (style.ratio > 0.0).then_some(style.ratio),
        align_items: align(style.align),
        align_self: style.align_self.map(align),
        justify_content: match style.justify {
            Justify::Start => JustifyContent::FLEX_START,
            Justify::Center => JustifyContent::CENTER,
            Justify::End | Justify::SafeEnd => JustifyContent::FLEX_END,
            Justify::SpaceBetween => JustifyContent::SPACE_BETWEEN,
            Justify::SpaceAround => JustifyContent::SPACE_AROUND,
            Justify::SpaceEvenly => JustifyContent::SPACE_EVENLY,
        },
        ..taffy::Style::default()
    }
}

pub(super) fn taffy_length<T: TaffyAuto + FromLength + FromPercent>(asked: Length) -> T {
    match asked {
        Length::Auto => T::AUTO,
        Length::Points(points) => length(points),
        Length::Fraction(part) => percent(part),
    }
}

fn shrink_in(around: &Style, style: &Style) -> f32 {
    let axis = around.direction;
    let along = style.length([Side::Width, Side::Height][axis as usize]);
    let is_held = matches!(along, Length::Points(_)) || style.ratio > 0.0;
    let is_free = is_held || around.scrolls.goes_along(axis);
    let by_size = if is_free { 0.0 } else { 1.0 };
    style.shrink.factor().unwrap_or(by_size)
}

fn build_taffy_tree(
    plan: &Plan,
    around: &Style,
    tree: &mut TaffyTree<Vec<f32>>,
    all: &mut Vec<taffy::NodeId>,
) {
    let style = taffy_style(&plan.style, around);
    let node = if plan.words.is_empty() {
        tree.new_leaf(style)
    } else {
        tree.new_leaf_with_context(style, plan.words.clone())
    };
    let node = node.expect("a leaf");
    all.push(node);
    for child in &plan.children {
        let at = all.len();
        build_taffy_tree(child, &plan.style, tree, all);
        tree.add_child(node, all[at]).expect("a child");
    }
}

fn taffy_rects(plan: &Plan, window: [f32; 2]) -> Vec<[f32; 4]> {
    let mut tree = TaffyTree::new();
    tree.disable_rounding();
    let mut all = Vec::new();
    build_taffy_tree(plan, &Style::default(), &mut tree, &mut all);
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
                    AvailableSpace::Definite(width) => width.max(longest_word(words)),
                    AvailableSpace::MinContent => longest_word(words),
                    AvailableSpace::MaxContent => f32::INFINITY,
                };
                let (widest, lines) = wrap_words(words, room);
                Size {
                    width: widest.ceil(),
                    height: LINE * lines as f32,
                }
            },
        );
        if words.is_some() {
            let top = style.padding.top.into_raw();
            let whole = if top.tag() == CompactLength::PERCENT_TAG {
                input.parent_size.width.unwrap_or(0.0)
            } else {
                1.0
            };
            let top = top.value() * whole;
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

fn padding_size(style: &Style, width: f32) -> [f32; 2] {
    let [left, top, right, bottom] = sides(style, Side::PADDINGS, width);
    [left + right, top + bottom]
}

fn has_height(style: &Style) -> bool {
    let sides = [Side::Height, Side::MaxHeight, Side::Top, Side::Bottom];
    sides
        .into_iter()
        .any(|side| style.length(side) != Length::Auto)
}

fn is_in_flow(style: &Style) -> bool {
    !style.absolute && !style.hidden
}

fn sides(style: &Style, sides: [Side; 4], width: f32) -> [f32; 4] {
    sides.map(|side| match style.length(side) {
        Length::Auto => 0.0,
        Length::Points(points) => points,
        Length::Fraction(part) => part * width,
    })
}

fn floats_up_or_down(style: &Style) -> bool {
    let is_auto = |side| style.length(side) == Length::Auto;
    is_auto(Side::MarginTop) || is_auto(Side::MarginBottom)
}

fn bends(plan: &Plan) -> bool {
    plan.style.shrink != 0.0.into() || plan.children.iter().any(bends)
}

// Whether something in a box can be less tall than it is, for which the box is too, only in ours.
fn gives_way_inside(plan: &Plan) -> bool {
    let is_column = plan.style.direction == Axis::Vertical;
    plan.children.iter().any(|child| {
        let style = &child.style;
        let is_as_tall = style.length(Side::Height) == Length::Auto;
        let is_told = !is_as_tall || style.length(Side::Basis) != Length::Auto;
        let keeps_height = is_column && shrink_in(&plan.style, style) == 0.0;
        let is_seen = is_in_flow(style) && !keeps_height;
        is_seen && (is_told || style.scrolls.goes_along(Axis::Vertical) || gives_way_inside(child))
    })
}

fn is_reliable_in_taffy(plan: &Plan, above: ParentContext) -> bool {
    let style = &plan.style;
    let row = above.style.direction == Axis::Horizontal;
    let is_part = |side| matches!(style.length(side), Length::Fraction(_));
    let is_set = |side| style.length(side) != Length::Auto;
    let widths = [Side::Width, Side::MinWidth, Side::MaxWidth];
    let along = if row {
        [Side::Width, Side::MinWidth, Side::MaxWidth]
    } else {
        [Side::Height, Side::MinHeight, Side::MaxHeight]
    };
    let has_vague_limit = is_part(Side::MinHeight) || is_part(Side::MaxHeight);
    let mut across = widths
        .into_iter()
        .chain(Side::MARGINS)
        .chain(Side::PADDINGS);
    let has_vague_width = !above.known && across.any(is_part);
    let is_over = match (style.length(Side::Height), style.length(Side::MaxHeight)) {
        (Length::Points(height), Length::Points(most)) => height > most,
        _ => false,
    };
    let is_uncapped = row && !above.known && is_set(Side::MaxWidth) || !row && is_over;
    let is_clamped_early =
        above.bends && !is_set(along[0]) && along[1..].iter().any(|side| is_set(*side));
    let is_rigid = above.bends && row && !matches!(style.length(Side::Width), Length::Points(_));
    let known = match style.length(Side::Width) {
        Length::Auto => {
            let [own, around] = [style, above.style].map(|style| Common::of(style, NONE));
            above.known && !row && !style.absolute && own.stretches(&around, 0)
        }
        Length::Points(_) => true,
        Length::Fraction(_) => above.known,
    };
    let [left, top, right, bottom] = sides(style, Side::MARGINS, 1.0);
    let margin = if row { left + right } else { top + bottom };
    let is_pulled = style.grow > 0.0 && margin < 0.0;
    let is_capped_outside = margin != 0.0 && is_set(along[2]);
    let is_padded_wrap = style.wraps && !known && padding_size(style, 1.0)[0] > 0.0;
    let is_padded_scroll =
        above.bends && style.scrolls.is_any() && padding_size(style, 1.0) != [0.0; 2];
    let is_vague_scroll = is_padded_scroll || style.scrolls == Scrolls::Horizontally && !known;
    let has_height = matches!(style.length(Side::Height), Length::Points(_));
    let is_padded_in_parts = Side::PADDINGS.into_iter().any(is_part);
    let has_limit_down = is_set(Side::MinHeight) || is_set(Side::MaxHeight);
    let has_missed_padding = is_padded_in_parts && (row || has_limit_down);
    let has_vague_gap = !known && is_part(Side::ColumnGap) || !has_height && is_part(Side::RowGap);
    let gets_low = above.bends && !row && gives_way_inside(plan);
    let below = ParentContext {
        style,
        known,
        ..above
    };
    !(has_vague_limit || has_vague_width || is_uncapped || is_clamped_early || is_padded_wrap)
        && !(is_rigid && shrink_in(above.style, style) == 0.0)
        && !(is_vague_scroll || is_pulled || is_capped_outside)
        && !(has_vague_gap || has_missed_padding || gets_low)
        && plan
            .children
            .iter()
            .all(|child| is_reliable_in_taffy(child, below))
}

fn breaks_own_rules(plan: &Plan, around: f32, places: &mut impl Iterator<Item = [f32; 4]>) -> bool {
    let style = &plan.style;
    let [across, down] = padding_size(style, around);
    let [_, _, width, height] = places.next().expect("a place for each");
    let is_cut = width < across + longest_word(&plan.words) - 0.01 || height < down - 0.01;
    let mut is_odd = is_cut && !style.hidden;
    for child in &plan.children {
        let mut own = places.by_ref().peekable();
        let [x, y, wide, tall] = *own.peek().expect("a place for each");
        let inside = if child.style.absolute {
            width
        } else {
            width - across
        };
        let [left, top, right, bottom] = sides(&child.style, Side::MARGINS, inside);
        let pads = padding_size(&child.style, inside);
        let main = style.direction as usize;
        let outer = [left + wide + right, top + tall + bottom];
        let is_swallowed = is_in_flow(&child.style) && outer[main] < pads[main] - 0.01;
        let sticks_out = if child.style.absolute {
            x - left < -0.01 || x + wide + right > width + 0.01
        } else if style.direction == Axis::Vertical {
            outer[0] > width - across + 0.01
        } else {
            floats_up_or_down(&child.style) && outer[1] > height - down + 0.01
        };
        let is_as_tall_as_needed = style.absolute && !has_height(style);
        let is_too_short = is_as_tall_as_needed && y + tall + bottom > height + 0.01;
        is_odd |= is_swallowed | sticks_out | (is_too_short && is_in_flow(&child.style));
        is_odd |= child_breaks_own_rules(child, inside, &mut own);
    }
    is_odd
}

fn child_breaks_own_rules(
    plan: &Plan,
    around: f32,
    places: &mut dyn Iterator<Item = [f32; 4]>,
) -> bool {
    breaks_own_rules(plan, around, &mut { places })
}

pub(super) fn are_near(some: &[[f32; 4]], others: &[[f32; 4]]) -> bool {
    let mut all = some.as_flattened().iter().zip(others.as_flattened());
    all.all(|(a, b)| (a - b).abs() < 0.05)
}

fn as_a_screen(plan: &Plan) -> Plan {
    let mut plan = plan.clone();
    plan.style.set(Side::Width, Length::Fraction(1.0));
    plan.style.set(Side::Height, Length::Fraction(1.0));
    (plan.style.absolute, plan.style.hidden) = (false, false);
    plan
}

pub(super) fn both_places(plan: &Plan, window: [f32; 2]) -> [Vec<[f32; 4]>; 2] {
    let plan = as_a_screen(plan);
    let ours = places(&plan, window, Grid::new(PIXELS_TOO_SMALL_TO_MATTER));
    [ours, taffy_rects(&plan, window)]
}

pub(super) fn differ(plan: &Plan, window: [f32; 2]) -> bool {
    let plan = as_a_screen(plan);
    let above = ParentContext {
        style: &Style::new(Axis::Vertical),
        known: true,
        bends: bends(&plan),
    };
    if !is_reliable_in_taffy(&plan, above) {
        return false;
    }
    let [ours, theirs] = both_places(&plan, window);
    !are_near(&ours, &theirs) && !breaks_own_rules(&plan, window[0], &mut theirs.into_iter())
}
