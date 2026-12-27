//! A place to sign with a finger. A line is drawn up to where the finger will be as it shows, and
//! only keeps where it was.

use aratu::canvas::{Canvas, Path, Stroke};
use aratu::prelude::*;

const WIDTH: f32 = 3.0;

struct Line {
    finger: u32,
    points: Vec<[f32; 2]>,
    ahead: [f32; 2],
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
        lines.push(Line {
            finger,
            points: Vec::new(),
            ahead: touch.at,
        });
    }
    if let Some(line) = lines.iter_mut().rfind(|line| line.finger == finger) {
        line.points.push(touch.at);
        line.ahead = touch.ahead;
    }
}

fn draw(canvas: &mut Canvas, lines: &[Line]) {
    for Line { points, ahead, .. } in lines {
        let line = Path::curve(points.iter().copied().chain([*ahead]));
        canvas.stroke(&line, Stroke::new(WIDTH).rounded(), theme::text());
    }
}
