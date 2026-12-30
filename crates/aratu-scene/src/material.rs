use std::sync::atomic::{AtomicU32, Ordering};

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

/// Glass that is one piece where it is close together, and that the system draws at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GlassGroup {
    number: u32,
    spacing: u32,
}

impl GlassGroup {
    /// Makes a group whose glass begins to join when it is as close as this, in points.
    pub fn new(spacing: f32) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        Self {
            number: NEXT.fetch_add(1, Ordering::Relaxed),
            spacing: spacing.to_bits(),
        }
    }

    pub const fn spacing(self) -> f32 {
        f32::from_bits(self.spacing)
    }
}

/// What the system shows behind its bars, menus and sheets, made of what is under it.
/// An app takes one of its constants and changes that, as a version may give it more parts.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Material {
    pub kind: MaterialKind,
    pub tint: Option<Rgba>,
    pub group: Option<GlassGroup>,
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
            group: None,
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

    /// Puts glass in a group, which is painted where its lowest glass is. Only iOS 26 and macOS 26 have them.
    pub const fn group(self, group: GlassGroup) -> Self {
        Self {
            group: Some(group),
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
