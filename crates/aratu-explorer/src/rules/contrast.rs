//! Texts and icons in a color that is too close to the one behind them.

use std::sync::LazyLock;

use aratu_ui::{Image, Inspected, Rect, Rgba};

use crate::finding::{Finding, Rule};
use crate::screen::{Screen, center_of};

const LEAST_FOR_TEXT: f32 = 3.0;
const LEAST_FOR_LARGE: f32 = 2.0;
const LEAST_FOR_HINT: f32 = 1.5;
const LEAST_FOR_ICON: f32 = 1.5;
const LARGE: f32 = 24.0;
const HUGE: f32 = 64.0;
const AROUND: f32 = 2.0;
const LEAST_PART: f32 = 0.5;
const LONG_ENOUGH: f32 = 24.0;

pub(crate) fn judge(screen: &Screen, picture: &Image, findings: &mut Vec<Finding>) {
    for (at, text, seen) in screen.texts() {
        findings.extend(faint(screen, picture, (at, text, seen)));
    }
}

static LIGHT: LazyLock<[f32; 256]> = LazyLock::new(|| {
    std::array::from_fn(|channel| {
        let part = channel as f32 / 255.0;
        if part <= 0.04045 {
            part / 12.92
        } else {
            ((part + 0.055) / 1.055).powf(2.4)
        }
    })
});

fn luminance(channels: [u8; 3]) -> f32 {
    let [red, green, blue] = channels.map(|channel| LIGHT[usize::from(channel)]);
    0.2126 * red + 0.7152 * green + 0.0722 * blue
}

pub(crate) fn ratio(one: [u8; 3], other: [u8; 3]) -> f32 {
    let [one, other] = [one, other].map(luminance);
    (one.max(other) + 0.05) / (one.min(other) + 0.05)
}

pub(crate) fn pixel(screen: &Screen, picture: &Image, [x, y]: [f32; 2]) -> Option<[u8; 3]> {
    let scale = picture.width() as f32 / screen.window.w;
    let [column, row] = [x, y].map(|side| (side * scale) as usize);
    let at = (row * picture.width() as usize + column) * 4;
    let is_inside = screen.window.contains(x, y);
    let pixels = picture.pixels();
    let pixel = pixels.get(at..at + 3).filter(|_| is_inside)?;
    pixel.try_into().ok()
}

// Bold letters cover more than half of their line, but never three quarters of it with what is around.
fn color_behind(screen: &Screen, picture: &Image, ink: Rect, own: Rgba) -> Option<([u8; 3], f32)> {
    let [left, top] = [ink.x, ink.y].map(|side| side - AROUND);
    let [across, down] = [ink.w, ink.h].map(|side| (side + 2.0 * AROUND).ceil() as usize);
    let points =
        (0..down).flat_map(|y| (0..across).map(move |x| [left + x as f32, top + y as f32]));
    let shown = points.filter_map(|at| pixel(screen, picture, at));
    let mut seen: Vec<(f32, [u8; 3])> = shown
        .map(|under| {
            let [red, green, blue] = under;
            let Rgba([r, g, b, _]) = own.over(Rgba::rgb(red, green, blue));
            (ratio([r, g, b], under), under)
        })
        .collect();
    seen.sort_unstable_by(|one, other| one.0.total_cmp(&other.0));
    let (contrast, under) = *seen.get(seen.len() * 3 / 4)?;
    Some((under, contrast))
}

fn faint(screen: &Screen, picture: &Image, there: (usize, &Inspected, Rect)) -> Option<Finding> {
    let (at, text, seen) = there;
    let control = screen.control_around(at).map(|(_, access)| access);
    let state = control.map(|access| access.state).unwrap_or_default();
    let is_huge = text.font_size.is_some_and(|size| size > HUGE);
    let mut around = screen.outward(at).filter_map(|at| screen.access(at));
    let is_off = around.any(|access| access.state.disabled);
    if is_off || state.adjustable || text.is_hidden_from_readers || is_huge {
        return None;
    }
    let is_hint = control.is_some_and(|it| it.field.is_some() && it.value.is_empty());
    let is_large = text.font_size.is_some_and(|size| size >= LARGE);
    let least = if is_hint {
        LEAST_FOR_HINT
    } else if text.text.is_empty() {
        LEAST_FOR_ICON
    } else if is_large || state.checked == Some(true) {
        LEAST_FOR_LARGE
    } else {
        LEAST_FOR_TEXT
    };
    let end = screen.keyboard.unwrap_or(screen.window.h);
    let open = Rect::new(0.0, screen.bars.top, screen.window.w, end - screen.bars.top);
    let shown = seen.intersection(open)?;
    text.looks.lines.iter().find_map(|line| {
        let color = line.color?;
        let ink = line.ink.intersection(shown)?;
        let is_enough = ink.w >= (line.ink.w * LEAST_PART).min(LONG_ENOUGH)
            && ink.h >= line.ink.h * LEAST_PART;
        if !is_enough || screen.is_covered(at, center_of(ink)) {
            return None;
        }
        let (under, contrast) = color_behind(screen, picture, ink, color)?;
        let [red, green, blue] = under;
        let Rgba(own) = color.over(Rgba::rgb(red, green, blue));
        let [own, under] = [&own[..3], &under].map(|it| format!("#{:02x}{:02x}{:02x}", it[0], it[1], it[2]));
        (contrast < least).then(|| {
            let name = screen.name(at);
            screen.finding(
                Rule::UnreadableText,
                (at, ink),
                format!("{name} is hard to read: {own} on {under}, a contrast of {contrast:.1} to 1"),
                format!(
                    "take colors that are at least {least:.1} to 1 apart, such as those of `theme`, \
                     which follow light and dark mode"
                ),
            )
        })
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn black_on_white_has_the_most_contrast() {
        let ([black, white], gray) = ([[0; 3], [255; 3]], [0x94, 0xa3, 0xb8]);
        assert!((ratio(black, white) - 21.0).abs() < 0.01);
        assert!((ratio(white, white) - 1.0).abs() < 0.01);
        assert!((ratio(gray, white) - 2.56).abs() < 0.01);
    }
}
