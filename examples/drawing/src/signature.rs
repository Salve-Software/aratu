//! A place to sign with a finger.

use std::cell::Cell;

use aratu::canvas::{Canvas, Path, Stroke};
use aratu::{Element, Pan, PanAxis, PanPhase, Signal, canvas, signal, text};

use crate::{ACCENT, line_color, text_color};

type Lines = Vec<Vec<[f32; 2]>>;

pub(crate) fn card() -> Element {
    let lines: Signal<Lines> = signal(Vec::new());
    let clear = text("Clear").font_size(15.0).color(ACCENT);
    let clear = clear.on_tap(move || lines.set(Vec::new()));
    let is_drawing = Cell::new(false);
    let write = move |pan: Pan| {
        lines.update(|lines| {
            if !is_drawing.replace(pan.phase == PanPhase::Moved) {
                lines.push(vec![pan.from]);
            }
            if let Some(line) = lines.last_mut() {
                line.push(pan.at);
            }
        });
    };
    let pad = canvas(move |canvas| lines.with(|lines| draw(canvas, lines)))
        .height(150.0)
        .on_pan(PanAxis::Any, write)
        .accessibility_label("Signature")
        .accessibility_value(move || lines.with(|lines| format!("{} lines", lines.len())));
    crate::card("Sign here", clear).child(pad)
}

fn draw(canvas: &mut Canvas, lines: &Lines) {
    let [width, height] = canvas.size();
    let base = Path::line([[0.0, height * 0.8], [width, height * 0.8]]);
    canvas.stroke(&base, Stroke::new(1.0), line_color()());
    for line in lines {
        let line = Path::curve(line.iter().copied());
        canvas.stroke(&line, Stroke::new(3.0).rounded(), text_color()());
    }
}
