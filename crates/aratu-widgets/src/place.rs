//! Where a widget is, and what it says of itself beside its picture.

use aratu_ui::{Moment, Rgba};

/// How large a widget is, by the choice of its user: a square, one twice as wide, or a square of four.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    Small,
    Medium,
    Large,
}

/// The place of a widget on the home screen. The clocks of the app, as `local_time` and `Moment::now`, stand at the
/// time at which the widget is seen, which may be later.
#[derive(Debug)]
pub struct Place {
    size: Size,
    room: [f32; 2],
    pub(crate) background: Option<Rgba>,
    pub(crate) opens: Option<String>,
    pub(crate) changes_at: Option<Moment>,
}

impl Size {
    // Android has as many sizes as a user can pull a widget to.
    #[cfg_attr(
        not(any(target_os = "android", test)),
        expect(dead_code, reason = "an iPhone tells which one it is")
    )]
    pub(crate) fn of([width, height]: [f32; 2]) -> Self {
        if width < 240.0 {
            Self::Small
        } else if height >= 300.0 {
            Self::Large
        } else if width >= 1.2 * height {
            Self::Medium
        } else {
            Self::Small
        }
    }
}

impl Place {
    pub(crate) fn new(size: Size, room: [f32; 2]) -> Self {
        Self {
            size,
            room,
            background: None,
            opens: None,
            changes_at: None,
        }
    }

    pub fn size(&self) -> Size {
        self.size
    }

    /// Returns the width and the height, in points, which are others on each phone.
    pub fn room(&self) -> [f32; 2] {
        self.room
    }

    /// Sets the color behind all of it, which is that of the window of the app without this. An iPhone leaves it out
    /// where its user has the home screen tinted or clear.
    pub fn background(&mut self, color: Rgba) {
        self.background = Some(color);
    }

    /// Opens the app by one of its links when the widget is tapped, as `my-app://tides/today`. `link` is for a part.
    pub fn opens(&mut self, link: impl Into<String>) {
        self.opens = Some(link.into());
    }

    /// Has it described again for this moment, as for when the next tide comes. The phone may be some minutes late.
    pub fn changes_at(&mut self, moment: Moment) {
        self.changes_at = Some(moment);
    }
}
