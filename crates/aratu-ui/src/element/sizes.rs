//! How large an element is, where it goes, and how it lays out what is in it.

use aratu_layout::{Align, Justify, Length, Side, Style};
use aratu_shell::Insets;

use super::Element;
use super::props::{IntoProp, Prop};

/// A reactive layout property: reads the signals and writes into the node's style.
pub(crate) type Restyle = Box<dyn Fn(&mut Style)>;

impl Element {
    fn layout_prop<T: 'static, Kind>(
        mut self,
        value: impl IntoProp<T, Kind>,
        apply: fn(&mut Style, T),
    ) -> Self {
        match value.into_prop().0 {
            Prop::Fixed(value) => apply(&mut self.layout, value),
            Prop::Reactive(value) => self
                .restyles
                .push(Box::new(move |style| apply(style, value()))),
        }
        self
    }

    fn length<Kind>(
        mut self,
        side: Side,
        length: fn(f32) -> Length,
        value: impl IntoProp<f32, Kind>,
    ) -> Self {
        match value.into_prop().0 {
            Prop::Fixed(value) => self.layout.set(side, length(value)),
            Prop::Reactive(value) => self
                .restyles
                .push(Box::new(move |style| style.set(side, length(value())))),
        }
        self
    }

    pub fn width<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.length(Side::Width, Length::Points, pixels)
    }

    pub fn height<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.length(Side::Height, Length::Points, pixels)
    }

    pub fn size(self, width: f32, height: f32) -> Self {
        self.width(width).height(height)
    }

    /// As wide as a part of the parent, from 0 to 1.
    pub fn width_fraction<Kind>(self, part: impl IntoProp<f32, Kind>) -> Self {
        self.length(Side::Width, Length::Part, part)
    }

    /// As tall as a part of the parent, from 0 to 1.
    pub fn height_fraction<Kind>(self, part: impl IntoProp<f32, Kind>) -> Self {
        self.length(Side::Height, Length::Part, part)
    }

    pub fn min_width<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.length(Side::LeastWidth, Length::Points, pixels)
    }

    pub fn max_width<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.length(Side::MostWidth, Length::Points, pixels)
    }

    pub fn min_height<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.length(Side::LeastHeight, Length::Points, pixels)
    }

    pub fn max_height<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.length(Side::MostHeight, Length::Points, pixels)
    }

    /// Takes up all of the parent's space.
    pub fn fill(self) -> Self {
        self.width_fraction(1.0).height_fraction(1.0)
    }

    pub fn grow<Kind>(self, factor: impl IntoProp<f32, Kind>) -> Self {
        self.layout_prop(factor, |style, factor| style.grow = factor)
    }

    /// How much the element yields when its siblings do not fit; the default is zero, as in Yoga.
    pub fn shrink<Kind>(self, factor: impl IntoProp<f32, Kind>) -> Self {
        self.layout_prop(factor, |style, factor| style.shrink = factor)
    }

    /// Takes a share of the parent's room among the siblings that do, whatever is in each one.
    pub fn flex<Kind>(self, share: impl IntoProp<f32, Kind>) -> Self {
        self.layout_prop(share, |style, share| {
            (style.grow, style.shrink) = (share, 1.0);
            style.set(Side::Basis, Length::Points(0.0));
            for least in [Side::LeastWidth, Side::LeastHeight] {
                if style.length(least) == Length::Auto {
                    style.set(least, Length::Points(0.0));
                }
            }
        })
    }

    /// While true, the element and its children leave the layout and the screen.
    pub fn hidden<Kind>(self, hidden: impl IntoProp<bool, Kind>) -> Self {
        self.layout_prop(hidden, |style, hidden| style.hidden = hidden)
    }

    pub fn wrap(mut self) -> Self {
        self.layout.wraps = true;
        self
    }

    pub fn padding<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.layout_prop(pixels, |style, pixels| style.padding = [pixels; 4])
    }

    /// Padding with its own amount on each side.
    pub fn padding_edges<Kind>(self, insets: impl IntoProp<Insets, Kind>) -> Self {
        self.layout_prop(insets, |style, insets| {
            style.padding = [insets.left, insets.top, insets.right, insets.bottom];
        })
    }

    /// Width over height: with one side set, the other follows.
    pub fn aspect_ratio(mut self, ratio: f32) -> Self {
        self.layout.ratio = ratio;
        self
    }

    /// Places the element by its insets inside its parent, above everything in the flow.
    pub fn absolute(mut self) -> Self {
        self.layout.absolute = true;
        self.overlay = true;
        self
    }

    pub fn top<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.length(Side::Top, Length::Points, pixels)
    }

    pub fn right<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.length(Side::Right, Length::Points, pixels)
    }

    pub fn bottom<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.length(Side::Bottom, Length::Points, pixels)
    }

    pub fn left<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.length(Side::Left, Length::Points, pixels)
    }

    /// The same distance from every edge of the parent, for an absolute element that covers it.
    pub fn inset(self, pixels: f32) -> Self {
        self.top(pixels).right(pixels).bottom(pixels).left(pixels)
    }

    pub fn margin_auto(mut self) -> Self {
        self.layout.margin_auto = true;
        self
    }

    pub fn gap<Kind>(self, pixels: impl IntoProp<f32, Kind>) -> Self {
        self.layout_prop(pixels, |style, pixels| style.gap = pixels)
    }

    /// Where the children sit across the row or the column, which they fill by default.
    pub fn align(mut self, align: Align) -> Self {
        self.layout.align = align;
        self
    }

    /// Where the element sits across its parent, whatever that says of its children.
    pub fn align_self(mut self, align: Align) -> Self {
        self.layout.align_self = Some(align);
        self
    }

    /// Where the children sit along the row or the column, when they leave room.
    pub fn justify(mut self, justify: Justify) -> Self {
        self.layout.justify = justify;
        self
    }

    /// Puts the children in the middle, both ways.
    pub fn center(self) -> Self {
        self.align(Align::Center).justify(Justify::Center)
    }
}
