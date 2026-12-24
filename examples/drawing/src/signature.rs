//! A place to sign with a finger.

use aratu::canvas::{Canvas, Path, Stroke};
use aratu::{Element, Signal, Touch, TouchPhase, canvas, signal, text};

use crate::{ACCENT, line_color, text_color};

const WIDTH: f32 = 3.0;

type Lines = Vec<Vec<[f32; 2]>>;

pub(crate) fn card() -> Element {
    let lines: Signal<Lines> = signal(Vec::new());
    let clear = text("Clear").font_size(15.0).color(ACCENT);
    let clear = clear.on_tap(move || lines.set(Vec::new()));
    let pad = canvas(move |canvas| lines.with(|lines| draw(canvas, lines)))
        .height(150.0)
        .on_touch(move |touch| lines.update(|lines| write(lines, touch)))
        .accessibility_label("Signature")
        .accessibility_value(move || lines.with(|lines| format!("{} lines", lines.len())));
    crate::card("Sign here", clear).child(pad)
}

fn write(lines: &mut Lines, touch: Touch) {
    match (touch.phase, lines.last_mut()) {
        (TouchPhase::Began, _) => lines.push(vec![touch.at]),
        (_, Some(line)) if line.last() != Some(&touch.at) => line.push(touch.at),
        _ => {}
    }
}

fn draw(canvas: &mut Canvas, lines: &Lines) {
    let [width, height] = canvas.size();
    let base = Path::line([[0.0, height * 0.8], [width, height * 0.8]]);
    canvas.stroke(&base, Stroke::new(1.0), line_color()());
    let ink = text_color()();
    for line in lines {
        if let [dot] = line[..] {
            canvas.fill(&Path::circle(dot, WIDTH / 2.0), ink);
        }
        let line = Path::curve(line.iter().copied());
        canvas.stroke(&line, Stroke::new(WIDTH).rounded(), ink);
    }
}
