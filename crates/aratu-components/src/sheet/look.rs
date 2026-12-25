use aratu_ui::{Rgba, Shadow};

/// How a sheet looks, apart from what it is made of.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SheetLook {
    /// The color over the app behind it.
    pub scrim: Rgba,
    pub shadow: Option<Shadow>,
    pub radius: f32,
    /// The radius of the corners at the bottom, which are out of the window at its whole height.
    pub bottom_radius: f32,
    /// How far it floats from the sides and the bottom of the window, below its whole height.
    pub margin: f32,
    /// How far under the bars of the system it begins at its whole height.
    pub top_margin: f32,
    pub has_handle: bool,
    /// Whether it gets smaller under the next sheet, with its top in sight over it, as on iOS.
    pub recedes: bool,
}

impl SheetLook {
    /// A sheet as those of iOS 26, which float until they are at their whole height.
    pub const FLOATING: Self = Self {
        scrim: Rgba::new(0, 0, 0, 51),
        shadow: None,
        radius: 38.0,
        bottom_radius: 54.0,
        margin: 8.0,
        top_margin: 0.0,
        has_handle: false,
        recedes: true,
    };
}

impl Default for SheetLook {
    fn default() -> Self {
        Self {
            scrim: Rgba::new(0, 0, 0, 115),
            shadow: Some(Shadow {
                color: Rgba::new(0, 0, 0, 50),
                blur: 28.0,
                offset: [0.0, -2.0],
                spread: 0.0,
            }),
            radius: 24.0,
            bottom_radius: 0.0,
            margin: 0.0,
            top_margin: 12.0,
            has_handle: true,
            recedes: false,
        }
    }
}
