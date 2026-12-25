//! Where an image goes in the box of its element.

use std::f32::consts::SQRT_2;

use aratu_image::Fit;
use aratu_scene::{ImageId, ImageStyle, Radii, Rect};

pub(super) fn may_leave_room(fit: Fit) -> bool {
    matches!(fit, Fit::Contain | Fit::Center)
}

// Takes the size of the image in points for `Fit::Center`, and otherwise in what it is in.
pub(super) fn painted_in(frame: Rect, size: [f32; 2], fit: Fit) -> Rect {
    let [w, h] = match fit {
        Fit::Cover | Fit::Fill => return frame,
        Fit::Contain => {
            let ratio = f32::min(frame.w / size[0], frame.h / size[1]);
            size.map(|side| side * ratio)
        }
        Fit::Center => [size[0].min(frame.w), size[1].min(frame.h)],
    };
    let x = frame.x + (frame.w - w) / 2.0;
    let y = frame.y + (frame.h - h) / 2.0;
    Rect::new(x, y, w, h)
}

pub(super) fn fitted(
    frame: Rect,
    (image, texels): (ImageId, [u32; 2]),
    size: [f32; 2],
    fit: Fit,
    radii: Radii,
) -> (Rect, ImageStyle) {
    let whole = [0, 0, texels[0] as u16, texels[1] as u16];
    let rect = painted_in(frame, size, fit);
    let source = match fit {
        Fit::Fill | Fit::Contain => whole,
        Fit::Cover => {
            let ratio = f32::max(frame.w / size[0], frame.h / size[1]);
            middle(texels, [frame.w / ratio, frame.h / ratio])
        }
        Fit::Center => {
            let share = [rect.w / size[0], rect.h / size[1]];
            middle(texels, [0, 1].map(|side| share[side] * texels[side] as f32))
        }
    };
    let radii = match fit {
        Fit::Center => radii_in_the_middle(radii, frame, rect),
        Fit::Cover | Fit::Contain | Fit::Fill => radii,
    };
    let style = ImageStyle::new(image.slot(), source).with_radii(radii);
    match fit {
        Fit::Fill => (rect, style),
        Fit::Contain | Fit::Cover | Fit::Center => (rect, style.keeps_proportions()),
    }
}

fn middle(texels: [u32; 2], shown: [f32; 2]) -> [u16; 4] {
    let part = |side: usize| {
        let all = texels[side] as f32;
        let shown = shown[side].round().clamp(1.0, all);
        [((all - shown) / 2.0).round() as u16, shown as u16]
    };
    let [[x, w], [y, h]] = [part(0), part(1)];
    [x, y, w, h]
}

// Cuts as deep into the corners of what is in the middle of a box as those of the box do.
fn radii_in_the_middle(radii: Radii, frame: Rect, shown: Rect) -> Radii {
    let away = [shown.x - frame.x, shown.y - frame.y];
    let within = radii.within([frame.w, frame.h]);
    Radii::each(within.map(|radius| {
        let [across, down] = away.map(|away| (radius - away).max(0.0));
        let past = across * across + down * down - radius * radius;
        if past <= 0.0 {
            return 0.0;
        }
        let sum = across + down;
        let depth = (sum - (sum * sum - 2.0 * past).max(0.0).sqrt()) / 2.0;
        depth * (2.0 + SQRT_2)
    }))
}
