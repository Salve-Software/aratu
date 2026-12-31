//! Layout properties.

use std::rc::Rc;

use aratu_layout::{Align, Arrange, Justify, Length, Side, Style};
use aratu_reactive::untrack;
use aratu_shell::Insets;

use super::Element;
use super::edges::ReadColor;
use super::props::{IntoProp, Prop};

pub(crate) type LayoutUpdate = Box<dyn Fn(&mut Style)>;

#[derive(Default)]
pub(crate) struct RareLayout {
    pub(crate) updates: Vec<LayoutUpdate>,
    pub(crate) padding: Option<LayoutUpdate>,
    pub(crate) sides_follow: bool,
    pub(crate) width_follows: bool,
    pub(crate) hidden: Option<Box<dyn Fn() -> bool>>,
    pub(crate) rules: Option<Rc<dyn Arrange>>,
    pub(crate) color_of_lines: Option<ReadColor>,
    pub(crate) rows_later: Vec<u32>,
    pub(crate) sides_later: Option<Rc<super::edges::SidesLater>>,
}

impl Element {
    pub(super) fn update_layout(&mut self, update: impl Fn(&mut Style) + 'static) {
        let rare = self.rare_layout.get_or_insert_default();
        rare.updates.push(Box::new(update));
    }

    fn follow(&mut self, side: Side, length: impl Fn() -> Length + 'static) {
        let has_width = side == Side::Width && untrack(&length) != Length::Auto;
        self.update_layout(move |style| style.set(side, length()));
        if has_width {
            self.rare_layout.get_or_insert_default().width_follows = true;
        }
    }

    fn layout_prop<T: 'static, Kind>(
        mut self,
        value: impl IntoProp<T, Kind>,
        apply: fn(&mut Style, T),
    ) -> Self {
        match value.into_prop().0 {
            Prop::Fixed(value) => apply(&mut self.layout, value),
            Prop::Reactive(value) => self.update_layout(move |style| apply(style, value())),
        }
        self
    }

    // What is set later counts, also over a padding that follows a signal.
    #[expect(clippy::inline_always, reason = "a fixed padding is one check then")]
    #[inline(always)]
    fn pad<T: Copy + 'static, Kind>(
        mut self,
        value: impl IntoProp<T, Kind>,
        is_beside: bool,
        apply: impl Fn(&mut Style, T) + 'static,
    ) -> Self {
        let value = match value.into_prop().0 {
            Prop::Fixed(value) if self.has_fixed_padding() => {
                apply(&mut self.layout, value);
                return self;
            }
            value => value.reader(),
        };
        self.pad_later(Box::new(move |style| apply(style, value())));
        if let Some(rare) = &mut self.rare_layout {
            rare.sides_follow |= is_beside;
        }
        self
    }

    pub(super) fn has_fixed_padding(&self) -> bool {
        (self.rare_layout.as_ref()).is_none_or(|rare| rare.padding.is_none())
    }

    fn pad_later(&mut self, update: LayoutUpdate) {
        let rare = self.rare_layout.get_or_insert_default();
        rare.padding = Some(match rare.padding.take() {
            Some(before) => Box::new(move |style| {
                before(style);
                update(style);
            }),
            None => update,
        });
    }

    fn pad_sides<const COUNT: usize, Kind>(
        self,
        sides: [Side; COUNT],
        pixels: impl IntoProp<f32, Kind>,
    ) -> Self {
        let is_beside = |side: &Side| matches!(side, Side::PaddingLeft | Side::PaddingRight);
        self.pad(pixels, sides.iter().any(is_beside), move |style, pixels| {
            for side in sides {
                style.set(side, Length::Points(pixels));
            }
        })
    }

    fn shift<Kind>(mut self, side: Side, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.floats = true;
        self.in_unit(side, Length::Points, pixels)
    }

    fn in_unit<Kind>(
        mut self,
        side: Side,
        unit: fn(f32) -> Length,
        value: impl IntoProp<f32, Kind>,
    ) -> Self {
        match value.into_prop().0 {
            Prop::Fixed(value) => self.layout.set(side, unit(value)),
            Prop::Reactive(value) => self.follow(side, move || unit(value())),
        }
        self
    }

    /// Sets any of the lengths, in points, as a fraction of what it is in or automatic.
    pub fn length<Kind>(mut self, side: Side, length: impl IntoProp<Length, Kind>) -> Self {
        if Side::PADDINGS.contains(&side) {
            let is_beside = matches!(side, Side::PaddingLeft | Side::PaddingRight);
            return self.pad(length, is_beside, move |style, length| {
                style.set(side, length);
            });
        }
        self.floats |= matches!(side, Side::Left | Side::Top | Side::Right | Side::Bottom);
        match length.into_prop().0 {
            Prop::Fixed(length) => self.layout.set(side, length),
            Prop::Reactive(length) => self.follow(side, length),
        }
        self.float_if_pulled()
    }

    pub fn width<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.in_unit(Side::Width, Length::Points, pixels)
    }

    pub fn height<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.in_unit(Side::Height, Length::Points, pixels)
    }

    pub fn size(self, width: f32, height: f32) -> Self {
        self.width(width).height(height)
    }

    /// Sets the width as a fraction of the parent's, from 0 to 1.
    pub fn width_fraction<Kind>(self, part: impl IntoProp<f32, Kind>) -> Self {
        self.in_unit(Side::Width, Length::Fraction, part)
    }

    /// Sets the height as a fraction of the parent's, from 0 to 1.
    pub fn height_fraction<Kind>(self, part: impl IntoProp<f32, Kind>) -> Self {
        self.in_unit(Side::Height, Length::Fraction, part)
    }

    pub fn min_width<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.in_unit(Side::MinWidth, Length::Points, pixels)
    }

    pub fn max_width<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.in_unit(Side::MaxWidth, Length::Points, pixels)
    }

    pub fn min_height<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.in_unit(Side::MinHeight, Length::Points, pixels)
    }

    pub fn max_height<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.in_unit(Side::MaxHeight, Length::Points, pixels)
    }

    /// Takes the whole size of the parent, or what its siblings leave. The root of the app and the
    /// screens of a `stack` or `tabs` do it by themselves, if they are given no size.
    pub fn fill(self) -> Self {
        self.width_fraction(1.0).height_fraction(1.0)
    }

    pub(crate) fn filling_window(mut self) -> Self {
        for side in [Side::Width, Side::Height] {
            if self.layout.length(side) == Length::Auto && self.layout.ratio == 0.0 {
                self.layout.set(side, Length::Fraction(1.0));
            }
        }
        self
    }

    // In a column with a height, which already makes it as wide as itself.
    pub(crate) fn filling_screen(self) -> Self {
        if self.has_own_height() {
            self
        } else {
            self.flex(1.0)
        }
    }

    // In a column that may be as tall as its content.
    pub(crate) fn filling_rest(self) -> Self {
        if self.has_own_height() {
            self
        } else {
            self.grow(1.0)
        }
    }

    fn has_own_height(&self) -> bool {
        let style = &self.layout;
        let is_given = style.length(Side::Height) != Length::Auto || style.ratio > 0.0;
        is_given || style.grow > 0.0 || style.absolute
    }

    pub fn grow<Kind>(self, factor: impl IntoProp<f32, Kind>) -> Self {
        self.layout_prop(factor, |style, factor| style.grow = factor)
    }

    /// Sets the share of the element when its line is too full. Without it a size in points is kept,
    /// and the rest gives way: a text wraps, and what scrolls gets shorter.
    pub fn shrink<Kind>(self, factor: impl IntoProp<f32, Kind>) -> Self {
        self.layout_prop(factor, |style, factor| style.shrink = factor.into())
    }

    /// Takes a share of the free space of the parent, whatever the size of the content.
    pub fn flex<Kind>(self, share: impl IntoProp<f32, Kind>) -> Self {
        self.layout_prop(share, |style, share| {
            (style.grow, style.shrink) = (share, 1.0.into());
            style.set(Side::Basis, Length::Points(0.0));
            for least in [Side::MinWidth, Side::MinHeight] {
                if style.length(least) == Length::Auto {
                    style.set(least, Length::Points(0.0));
                }
            }
        })
    }

    /// Removes the element from the layout and the screen while true. Said more than once, it is
    /// hidden while any of them is.
    pub fn hidden<Kind>(mut self, hidden: impl IntoProp<bool, Kind>) -> Self {
        self.hide_when(hidden.into_prop().0);
        self
    }

    pub(super) fn hide_when(&mut self, hidden: Prop<bool>) {
        let hidden = match hidden {
            Prop::Fixed(false) => return,
            Prop::Fixed(true) if self.show.is_none() => {
                self.layout.hidden = true;
                return;
            }
            hidden => hidden.reader(),
        };
        let rare = self.rare_layout.get_or_insert_default();
        rare.hidden = Some(match rare.hidden.take() {
            Some(before) => Box::new(move || before() || hidden()),
            None => hidden,
        });
    }

    pub fn wrap(mut self) -> Self {
        self.layout.wraps = true;
        self
    }

    pub fn padding<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.pad(pixels, true, |style, pixels| {
            style.set_padding([pixels; 4]);
        })
    }

    /// Sets the padding of the left and of the right. Of two that set the same side, the later one
    /// counts: `.padding(16.0).padding_top(0.0)`.
    pub fn padding_horizontal<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.pad_sides([Side::PaddingLeft, Side::PaddingRight], pixels)
    }

    /// Sets the padding of the top and of the bottom.
    pub fn padding_vertical<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.pad_sides([Side::PaddingTop, Side::PaddingBottom], pixels)
    }

    pub fn padding_top<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.pad_sides([Side::PaddingTop], pixels)
    }

    pub fn padding_right<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.pad_sides([Side::PaddingRight], pixels)
    }

    pub fn padding_bottom<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.pad_sides([Side::PaddingBottom], pixels)
    }

    pub fn padding_left<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.pad_sides([Side::PaddingLeft], pixels)
    }

    /// Sets the padding of all sides, as those that `safe_area` returns. Sides add up:
    /// `Insets::horizontal(16.0) + Insets::top(8.0)`.
    pub fn padding_edges<Kind>(self, insets: impl IntoProp<Insets, Kind>) -> Self {
        self.pad(insets, true, |style, insets| {
            style.set_padding([insets.left, insets.top, insets.right, insets.bottom]);
        })
    }

    /// Sets the ratio of width to height, used when only one of them is set.
    pub fn aspect_ratio(mut self, ratio: f32) -> Self {
        self.layout.ratio = ratio;
        self
    }

    /// Places the element with `top`, `right`, `bottom` and `left` inside its parent. It covers
    /// what is in the flow and is not `relative`, and the absolute elements before it.
    pub fn absolute(mut self) -> Self {
        self.layout.absolute = true;
        self.floats = true;
        self
    }

    /// Paints the element over the ones before it in the same parent, also over the absolute ones, as
    /// in CSS. It stays in the flow.
    pub fn relative(mut self) -> Self {
        self.layout.relative = true;
        self
    }

    pub fn top<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.shift(Side::Top, pixels)
    }

    pub fn right<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.shift(Side::Right, pixels)
    }

    pub fn bottom<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.shift(Side::Bottom, pixels)
    }

    pub fn left<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.shift(Side::Left, pixels)
    }

    /// Sets the same distance from the four edges of the parent.
    pub fn inset(self, pixels: f32) -> Self {
        self.top(pixels).right(pixels).bottom(pixels).left(pixels)
    }

    /// Keeps the four sides apart from what is around the element. Less than zero pulls it over
    /// its neighbors.
    pub fn margin<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        let element = self.layout_prop(pixels, |style, pixels| set_margins(style, [pixels; 4]));
        element.float_if_pulled()
    }

    /// Sets a margin for each side.
    pub fn margin_edges<Kind>(self, insets: impl IntoProp<Insets, Kind>) -> Self {
        let element = self.layout_prop(insets, |style, insets| {
            let Insets {
                top,
                right,
                bottom,
                left,
            } = insets;
            set_margins(style, [left, top, right, bottom]);
        });
        element.float_if_pulled()
    }

    fn float_if_pulled(mut self) -> Self {
        self.floats |= self.layout.may_cover();
        self
    }

    /// Lets the margins take the room that is left, the same on opposite sides.
    pub fn margin_auto(mut self) -> Self {
        for side in Side::MARGINS {
            self.layout.set(side, Length::Auto);
        }
        self
    }

    pub fn gap<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.layout_prop(pixels, |style, pixels| style.set_gaps([pixels; 2]))
    }

    /// Sets the gap between children side by side, apart from the one between those over others.
    pub fn column_gap<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.in_unit(Side::ColumnGap, Length::Points, pixels)
    }

    /// Sets the gap between children over others, apart from the one between those side by side.
    pub fn row_gap<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.in_unit(Side::RowGap, Length::Points, pixels)
    }

    /// Lays the children out from the other end, the first one last.
    pub fn reverse(mut self) -> Self {
        self.layout.reversed = true;
        self
    }

    /// Lays out the children by rules of the app, in the place of the ones of rows and columns. A
    /// child that they put over another has to be `absolute`.
    pub fn arrange(mut self, rules: Rc<dyn Arrange>) -> Self {
        self.rare_layout.get_or_insert_default().rules = Some(rules);
        self
    }

    /// Aligns the children across the main axis. By default they fill it.
    pub fn align(mut self, align: Align) -> Self {
        self.layout.align = align;
        self
    }

    /// Aligns this element across the main axis of its parent.
    pub fn align_self(mut self, align: Align) -> Self {
        self.layout.align_self = Some(align);
        self
    }

    /// Distributes the children along the main axis.
    pub fn justify(mut self, justify: Justify) -> Self {
        self.layout.justify = justify;
        self
    }

    /// Centers the children on both axes.
    pub fn center(self) -> Self {
        self.align(Align::Center).justify(Justify::Center)
    }
}

fn set_margins(style: &mut Style, margins: [f32; 4]) {
    for (side, points) in Side::MARGINS.into_iter().zip(margins) {
        style.set(side, Length::Points(points));
    }
}
