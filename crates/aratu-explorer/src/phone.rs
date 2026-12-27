//! The phones that an app is looked at on.

use aratu_ui::{Appearance, Headless, Insets};

/// A phone, and what its user chose in the settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Phone {
    /// The one of `Headless::launch`.
    Usual,
    Dark,
    /// 320 by 568 points, as the first iPhone SE.
    Small,
    OnItsSide,
    /// With text at 200%.
    LargeText,
    SmallWithLargeText,
    SmallWithBoldText,
    /// For more contrast, less motion and nothing that shines through.
    MoreContrast,
}

impl Phone {
    /// Turns the phone of a test into this one.
    pub fn give_to(self, app: &mut Headless) {
        let bars = |top, bottom, aside| Insets {
            top,
            bottom,
            left: aside,
            right: aside,
        };
        let (size, bars, keyboard) = match self {
            Self::Small | Self::SmallWithLargeText | Self::SmallWithBoldText => {
                ([320.0, 568.0], bars(20.0, 0.0, 0.0), 253.0)
            }
            Self::OnItsSide => ([844.0, 390.0], bars(0.0, 21.0, 59.0), 210.0),
            _ => ([390.0, 844.0], bars(59.0, 34.0, 0.0), 336.0),
        };
        let is_enlarged = matches!(self, Self::LargeText | Self::SmallWithLargeText);
        let appearance = if self == Self::Dark {
            Appearance::Dark
        } else {
            Appearance::Light
        };
        app.set_size(size[0], size[1]);
        app.set_safe_area(bars);
        app.set_keyboard(keyboard);
        app.set_text_scale(if is_enlarged { 2.0 } else { 1.0 });
        app.set_appearance(appearance);
        app.set_bold_text(self == Self::SmallWithBoldText);
        let is_calm = self == Self::MoreContrast;
        app.set_more_contrast(is_calm);
        app.set_reduced_transparency(is_calm);
        app.set_reduced_motion(is_calm);
    }
}
