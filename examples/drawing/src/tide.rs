//! The tide along a day, and how high it is at the hour under the finger.

use std::f32::consts::{PI, TAU};

use aratu::canvas::{Canvas, Path, Stroke};
use aratu::{Element, Gradient, Justify, PanAxis, Rgba, Signal, canvas, column, row, text};

use crate::{ACCENT, line_color, muted_color, text_color};

const HIGHEST: f32 = 3.0;
const STEPS: usize = 96;
const TOP: f32 = 12.0;

fn height_at(hour: f32) -> f32 {
    1.4 + 1.05 * ((hour - 3.2) / 12.42 * TAU).cos() + 0.2 * (hour / 24.0 * TAU).cos()
}

fn clock(hour: f32) -> String {
    let minutes = (hour * 60.0).round() as u32;
    format!("{:02}:{:02}", minutes / 60, minutes % 60)
}

pub(crate) fn card_label(hour: f32) -> String {
    format!("{:.1} m at {}", height_at(hour), clock(hour))
}

pub(crate) fn card(hour: Signal<f32>) -> Element {
    let now = text(move || card_label(hour.get()))
        .font_size(15.0)
        .color(ACCENT);
    let choose = move |x: f32, width: f32| hour.set((x / width).clamp(0.0, 1.0) * 24.0);
    let chart = canvas(move |canvas| draw(canvas, hour.get()))
        .height(180.0)
        .on_tap_at(move |tap| choose(tap.about[0] + tap.size[0] / 2.0, tap.size[0]))
        .on_pan(PanAxis::Horizontal, move |pan| {
            choose(pan.at[0], pan.size[0]);
        })
        .accessibility_label("Chart of the tide")
        .accessibility_value(move || card_label(hour.get()));
    let hours = [0, 6, 12, 18, 24].map(|hour| {
        let hour = text(format!("{hour}h"));
        hour.font_size(12.0).color(muted_color())
    });
    let hours = row().justify(Justify::Between).children(hours);
    crate::card("Tide", now).child(column().gap(6.0).child(chart).child(hours))
}

fn draw(canvas: &mut Canvas, hour: f32) {
    let [width, height] = canvas.size();
    let place = |hour: f32| {
        let part = height_at(hour) / HIGHEST;
        [hour / 24.0 * width, height - part * (height - TOP)]
    };
    for metres in 0..=3 {
        let y = height - metres as f32 / HIGHEST * (height - TOP);
        let y = y.min(height - 0.5);
        let line = Path::line([[0.0, y], [width, y]]);
        canvas.stroke(&line, Stroke::new(1.0).dashed([3.0, 4.0]), line_color()());
    }
    let curve = Path::curve((0..=STEPS).map(|step| place(step as f32 / STEPS as f32 * 24.0)));
    let mut water = curve.clone();
    water
        .line_to([width, height])
        .line_to([0.0, height])
        .close();
    let fade = Gradient {
        from: Rgba::new(0x0f, 0x94, 0x88, 130),
        to: Rgba::new(0x0f, 0x94, 0x88, 10),
        radians: PI,
    };
    canvas.fill(&water, fade);
    canvas.stroke(&curve, Stroke::new(2.5).rounded(), ACCENT);

    let at = place(hour);
    let mark = Path::line([[at[0], 0.0], [at[0], height]]);
    canvas.stroke(&mark, Stroke::new(1.0), text_color()());
    canvas.fill(&Path::circle(at, 6.0), Rgba::WHITE);
    canvas.stroke(&Path::circle(at, 6.0), Stroke::new(3.0), ACCENT);
}
