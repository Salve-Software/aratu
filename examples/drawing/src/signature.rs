//! A place to sign with a finger.

use aratu::canvas::{Canvas, Path, Stroke};
use aratu::{Element, Rgba, Shadow, Signal, Touch, TouchPhase, canvas, light_dark, signal, text};
use support::script;

use crate::{ACCENT, SCRIPT_INTERVAL, line_color, text_color};

const WIDTH: f32 = 3.0;
const POINTS_WRITTEN: usize = 400;

const HOLLOW: Shadow = Shadow {
    color: Rgba::new(0, 0, 0, 46),
    blur: 6.0,
    offset: [0.0, 2.0],
    spread: 0.0,
};

#[derive(Default, PartialEq)]
struct Line {
    points: Vec<[f32; 2]>,
    ahead: Option<[f32; 2]>,
}

type Lines = Vec<Line>;

pub(crate) fn card(is_written: bool) -> Element {
    let lines: Signal<Lines> = signal(Vec::new());
    if is_written {
        script::every(SCRIPT_INTERVAL, move |step| {
            lines.update(|lines| write_wave(lines, step % POINTS_WRITTEN));
        });
    }
    let clear = text("Clear").font_size(15.0).color(ACCENT).padding(6.0);
    let clear = clear.on_tap(move || lines.set(Vec::new()));
    let pad = canvas(move |canvas| lines.with(|lines| draw(canvas, lines)))
        .height(150.0)
        .radius(12.0)
        .background(light_dark(Rgba::hex(0xf6f9f8), Rgba::hex(0x101615)))
        .inner_shadow(HOLLOW)
        .on_touch(move |touch| lines.update(|lines| write(lines, touch)))
        .accessibility_label("Signature")
        .accessibility_value(move || lines.with(|lines| format!("{} lines", lines.len())));
    crate::card("Sign here", clear).child(pad)
}

fn write(lines: &mut Lines, touch: Touch) {
    if touch.phase == TouchPhase::Began {
        lines.push(Line::default());
    }
    if let Some(line) = lines.last_mut() {
        line.points.push(touch.at);
        line.ahead = Some(touch.ahead);
    }
}

fn write_wave(lines: &mut Lines, step: usize) {
    let part = step as f32 / POINTS_WRITTEN as f32;
    let point = [10.0 + 320.0 * part, 60.0 + 40.0 * (part * 60.0).sin()];
    match lines.last_mut() {
        Some(line) if step > 0 => line.points.push(point),
        _ => {
            *lines = vec![Line {
                points: vec![point],
                ahead: None,
            }];
        }
    }
}

fn draw(canvas: &mut Canvas, lines: &Lines) {
    let [width, height] = canvas.size();
    let base = Path::line([[0.0, height * 0.8], [width, height * 0.8]]);
    canvas.stroke(&base, Stroke::new(1.0), line_color()());
    let ink = text_color()();
    for Line { points, ahead } in lines {
        let line = Path::curve(points.iter().copied().chain(*ahead));
        canvas.stroke(&line, Stroke::new(WIDTH).rounded(), ink);
    }
}
