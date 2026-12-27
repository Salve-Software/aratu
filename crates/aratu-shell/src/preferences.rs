/// What the user asked of all apps, in the settings of the system. `added_weight` is how much heavier
/// letters are than an app wrote them, in the units of a font's weight.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Preferences {
    pub reduced_motion: bool,
    pub added_weight: i16,
    pub more_contrast: bool,
    pub reduced_transparency: bool,
}

impl Preferences {
    /// Those of a phone where nobody changed them.
    pub const NONE: Self = Self {
        reduced_motion: false,
        added_weight: 0,
        more_contrast: false,
        reduced_transparency: false,
    };
    /// The `added_weight` of the bold text of this system.
    pub const BOLD_TEXT: i16 = if cfg!(target_os = "android") {
        300
    } else {
        200
    };
}
