use crate::Rgba;

/// How a material lets what is under it through.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum MaterialKind {
    Glass,
    ClearGlass,
    Bar,
    UltraThin,
    Thin,
    Regular,
    Thick,
}

/// What the system shows behind its bars, menus and sheets, made of what is under it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Material {
    pub kind: MaterialKind,
    pub tint: Option<Rgba>,
    pub is_interactive: bool,
}

impl Material {
    /// The glass of bars and round buttons since iOS 26 and macOS 26. Before them, `REGULAR`.
    pub const GLASS: Self = Self::of(MaterialKind::Glass);
    /// A glass that shows more of what is under it, for controls over photos and videos.
    pub const CLEAR_GLASS: Self = Self::of(MaterialKind::ClearGlass);
    /// The blur of bars before the glass.
    pub const BAR: Self = Self::of(MaterialKind::Bar);
    pub const ULTRA_THIN: Self = Self::of(MaterialKind::UltraThin);
    pub const THIN: Self = Self::of(MaterialKind::Thin);
    pub const REGULAR: Self = Self::of(MaterialKind::Regular);
    pub const THICK: Self = Self::of(MaterialKind::Thick);

    const fn of(kind: MaterialKind) -> Self {
        Self {
            kind,
            tint: None,
            is_interactive: false,
        }
    }

    /// Gives it a color. Over a blur the color is painted, so it has to let some of it through.
    pub const fn tint(self, color: Rgba) -> Self {
        Self {
            tint: Some(color),
            ..self
        }
    }

    /// Lets glass light up and grow under a finger, for buttons and other controls. Only iOS has it.
    pub const fn interactive(self) -> Self {
        Self {
            is_interactive: true,
            ..self
        }
    }
}
