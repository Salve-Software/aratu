//! A line that draws itself as its screen opens, over its hours, and tells its value at a finger.

use aratu::canvas::{Canvas, Path, Stroke, TextStyle};
use aratu::prelude::*;

const LEVELS: [f32; 13] = [
    1.1, 0.6, 0.4, 0.9, 1.7, 2.3, 2.4, 1.9, 1.2, 0.7, 0.6, 1.1, 1.8,
];
const HIGHEST: f32 = 2.6;
const EDGE: f32 = 12.0;
const HOUR: TextStyle = TextStyle::new(12.0)
    .text_align(TextAlign::Center)
    .text_align_vertical(TextAlign::End);

pub(crate) fn sample() -> Element {
    let (drawn, touched) = (signal(0.0), signal(None));
    animate_by(drawn, 1.0, (1.2, Curve::EASE_IN_OUT));
    let told = move || match touched.get() {
        Some(at) => format!("{:.1} m at {}:00", LEVELS[at], at * 2),
        None => "Touch the chart".to_owned(),
    };
    let chart = canvas(move |canvas| draw(canvas, drawn.get(), touched.get()))
        .height(200.0)
        .on_touch(move |touch| {
            let part = (touch.at[0] - EDGE) / (touch.size[0] - 2.0 * EDGE);
            let nearest = (part.clamp(0.0, 1.0) * (LEVELS.len() - 1) as f32).round() as usize;
            let is_down = matches!(touch.phase, TouchPhase::Began | TouchPhase::Moved);
            touched.set(is_down.then_some(nearest));
        })
        .accessibility_label("Chart of the tide");
    let chart = card().child(heading(told)).child(chart);
    page("The tide").child(chart).into()
}

fn draw(canvas: &mut Canvas, drawn: f32, touched: Option<usize>) {
    let [width, bottom] = canvas.size();
    let step = (width - 2.0 * EDGE) / (LEVELS.len() - 1) as f32;
    let [_, line] = canvas.measure_text("24h", HOUR);
    for hour in [0, 6, 12, 18, 24] {
        let x = EDGE + step * hour as f32 / 2.0;
        canvas.text(format!("{hour}h"), [x, bottom], HOUR, theme::muted_text());
    }
    let height = bottom - line - 4.0;
    let place = |(at, level): (usize, &f32)| {
        let x = EDGE + step * at as f32;
        [x, height * (1.0 - level / HIGHEST)]
    };
    let points: Vec<_> = LEVELS.iter().enumerate().map(place).collect();
    let line = Path::curve(points.iter().copied());
    let mut under = line.clone();
    under
        .line_to([width - EDGE, height])
        .line_to([EDGE, height])
        .close();
    let accent = theme::accent();
    let fade = Gradient::new([accent.with_opacity(0.35), Rgba::TRANSPARENT]);
    let so_far = Path::rect(Rect::new(0.0, 0.0, width * drawn, height));
    canvas.clip(&so_far, |canvas| {
        canvas.fill(&under, fade);
        canvas.stroke(&line, Stroke::new(3.0).rounded(), accent);
    });
    if let Some(at) = touched {
        let [x, y] = points[at];
        let mark = Path::line([[x, 0.0], [x, height]]);
        canvas.stroke(&mark, Stroke::new(1.0), theme::muted_text());
        canvas.fill(&Path::circle([x, y], 6.0), accent);
    }
}
