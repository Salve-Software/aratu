//! What has another name in CSS and in other kits, where the compiler proposes a wrong one or
//! nothing. It ends the build too, and tells the name that it has here.

use aratu_scene::Rgba;
use aratu_shell::Appearance;

use super::Element;
use crate::appearance;

#[doc(hidden)]
#[deprecated(note = "a color is `Rgba::hex(0x2563eb)`, or one of the theme: `theme::accent`")]
pub type Color = Rgba;

#[doc(hidden)]
#[deprecated(note = "it is `Appearance::Dark`, and `light_dark(light, dark)` is a color for each")]
pub type ColorScheme = Appearance;

#[doc(hidden)]
#[deprecated(note = "it is `appearance()`, and `light_dark(light, dark)` is a color for each")]
#[cfg_attr(debug_assertions, track_caller)]
pub fn color_scheme() -> Appearance {
    appearance()
}

macro_rules! signposts {
    ($([$($name:ident)*] $sign:ident $message:literal, $note:literal;)*) => {
        $(
            #[diagnostic::on_unimplemented(message = $message, label = "not by this name", note = $note)]
            pub trait $sign {}
        )*

        #[doc(hidden)]
        impl Element {
            $($(
                pub fn $name(self, _: impl $sign) -> Self {
                    self
                }
            )*)*
        }
    };
}

signposts! {
    [on_click] IsOnTap
        "a tap is heard by `.on_tap(move || ..)`",
        "`.on_press(move |is_down| ..)` hears a finger come and go";
    [align_items] IsAlign
        "children are aligned by `.align(Align::Center)`, across their row or column",
        "`.justify(..)` puts them along it, and `.center()` in the middle of both";
    [justify_content] IsJustify
        "children are put along their row or column by `.justify(Justify::SpaceBetween)`",
        "the others are `Start`, `Center`, `End`, `SpaceAround` and `SpaceEvenly`";
    [spacing] IsGap
        "the room between children is set by `.gap(8.0)`",
        "it is a property of their parent";
    [z_index] IsOver
        "a child is over the ones before it, and there are no numbers",
        "`.relative()` paints one over the `.absolute()` ones before it too";
    [font_weight] IsWeight
        "the weight of letters is set by `.weight(Weight::BOLD)`",
        "any other is `Weight(650)`";
    [text_color foreground_color] IsColor
        "letters and icons are painted by `.color(theme::accent)`",
        "`.background(..)` is what is behind them";
    [border_radius] IsRadius
        "corners are rounded by `.radius(12.0)`",
        "`.corner_radius(Corners::TOP, 12.0)` is for corners that differ from the others";
    [line_limit number_of_lines] IsMaxLines
        "the lines of a text are limited by `.max_lines(1)`",
        "the last one ends with an ellipsis, but for `.without_ellipsis()`";
    [margin_top margin_right margin_bottom margin_left margin_horizontal margin_vertical] IsMargin
        "the margins of the sides are set by `.margin_edges(Insets::top(8.0))`",
        "between children, a `.gap(8.0)` of their parent is what is meant most often";
}
