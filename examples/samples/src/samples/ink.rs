//! A place to sign with a finger.

use aratu::canvas::{Canvas, Path, Stroke};
use aratu::components::{ButtonKind, button, page, theme};
use aratu::{Element, Touch, TouchPhase, canvas, signal};

const WIDTH: f32 = 3.0;

struct Line {
    finger: u32,
    points: Vec<[f32; 2]>,
}

pub(crate) fn sample() -> Element {
    let lines = signal(Vec::new());
    let pad = canvas(move |canvas| lines.with(|lines| draw(canvas, lines)))
        .height(220.0)
        .radius(12.0)
        .background(theme::surface)
        .border(1.0, theme::border)
        .on_touch(move |touch| lines.update(|lines| write(lines, touch)))
        .accessibility_label("Signature")
        .accessibility_value(move || format!("{} lines", lines.with(Vec::len)));
    let undo = button("Undo")
        .kind(ButtonKind::Secondary)
        .disabled(move || lines.with(Vec::is_empty))
        .on_tap(move || lines.update(|lines| drop(lines.pop())));
    page("Sign here").child(pad).child(undo).into()
}

fn write(lines: &mut Vec<Line>, touch: Touch) {
    let finger = touch.finger;
    if touch.phase == TouchPhase::Began {
        let points = Vec::new();
        lines.push(Line { finger, points });
    }
    if let Some(line) = lines.iter_mut().rfind(|line| line.finger == finger) {
        line.points.push(touch.at);
    }
}

fn draw(canvas: &mut Canvas, lines: &[Line]) {
    for Line { points, .. } in lines {
        let line = Path::curve(points.iter().copied());
        canvas.stroke(&line, Stroke::new(WIDTH).rounded(), theme::text());
    }
}
