//! Where a menu goes: under what opened it, or over it where there is more room.

use aratu_ui::{Rect, text_scale, window_safe_area, window_size};

pub(super) const WIDTH: f32 = 230.0;
const MARGIN: f32 = 12.0;
const GAP: f32 = 6.0;

pub(super) struct Place {
    pub(super) x: f32,
    pub(super) y: f32,
    pub(super) room: f32,
}

pub(super) fn width() -> f32 {
    let [window, _] = window_size();
    (WIDTH * text_scale()).min(window - 2.0 * MARGIN)
}

pub(super) fn placed(anchor: Rect, height: f32) -> Place {
    let ([window, bottom], area) = (window_size(), window_safe_area());
    let most = (window - width() - MARGIN).max(MARGIN);
    let x = (anchor.x + anchor.w - width()).clamp(MARGIN, most);
    let below = anchor.y + anchor.h + GAP;
    let room_below = bottom - area.bottom - MARGIN - below;
    let room_above = anchor.y - GAP - area.top - MARGIN;
    if height <= room_below || room_below >= room_above {
        return Place {
            x,
            y: below,
            room: room_below,
        };
    }
    Place {
        x,
        y: anchor.y - GAP - height.min(room_above),
        room: room_above,
    }
}
