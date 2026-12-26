//! The tide along a day, and how high it is at the hour under the finger.

use std::f32::consts::TAU;

use aratu::canvas::{Canvas, Path, Stroke, TextStyle};
use aratu::{
    Element, Gradient, PanAxis, Rect, Rgba, Signal, TextAlign, canvas, signal, text, text_scale,
};

use crate::{ACCENT, card_color, line_color, muted_color, text_color};

const HIGHEST: f32 = 3.0;
const STEPS: usize = 96;
const HOURS: [u8; 5] = [0, 6, 12, 18, 24];
const LEVEL: TextStyle = TextStyle::new(12.0).text_align_vertical(TextAlign::Center);
const HOUR: TextStyle = TextStyle::new(12.0)
    .text_align(TextAlign::Center)
    .text_align_vertical(TextAlign::End);
const NOW: TextStyle = LEVEL.text_align(TextAlign::Center).bold().tabular_figures();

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
    let plot = signal(Rect::default());
    let choose = move |x: f32| {
        let plot = plot.get();
        hour.set(((x - plot.x) / plot.w).clamp(0.0, 1.0) * 24.0);
    };
    let draw = move |canvas: &mut Canvas| {
        let room = plot_in(canvas);
        plot.set(room);
        draw(canvas, room, hour.get());
    };
    let chart = canvas(draw)
        .height(move || 150.0 + 30.0 * text_scale())
        .on_tap_at(move |tap| choose(tap.about[0] + tap.size[0] / 2.0))
        .on_pan(PanAxis::Horizontal, move |pan| choose(pan.at[0]))
        .accessibility_label("Chart of the tide")
        .accessibility_value(move || card_label(hour.get()));
    crate::card("Tide", now).child(chart)
}

// Where the tide is drawn: what is left beside the levels, over the hours and under the tag.
fn plot_in(canvas: &mut Canvas) -> Rect {
    let [width, height] = canvas.size();
    let [beside, line] = canvas.measure_text("3 m", LEVEL);
    let (left, top) = (beside + 8.0, line + 4.0);
    Rect::new(left, top, width - left, height - top - line - 6.0)
}

fn place_in(plot: Rect, hour: f32, metres: f32) -> [f32; 2] {
    let up = metres / HIGHEST * plot.h;
    [plot.x + hour / 24.0 * plot.w, plot.y + plot.h - up]
}

// The place nearest to `x` for the middle of something this wide that stays in the plot.
fn inside(plot: Rect, x: f32, wide: f32) -> f32 {
    let half = wide / 2.0;
    x.min(plot.x + plot.w - half).max(plot.x + half)
}

fn draw(canvas: &mut Canvas, plot: Rect, hour: f32) {
    draw_axes(canvas, plot);
    draw_water(canvas, plot);
    draw_mark(canvas, plot, hour);
}

fn draw_axes(canvas: &mut Canvas, plot: Rect) {
    let muted = muted_color()();
    for metres in 0..=3 {
        let ends = [0.0, 24.0].map(|hour| place_in(plot, hour, metres as f32));
        let dashed = Stroke::new(1.0).dashed([3.0, 4.0]);
        canvas.stroke(&Path::line(ends), dashed, line_color()());
        canvas.text(format!("{metres} m"), [0.0, ends[0][1]], LEVEL, muted);
    }
    let bottom = canvas.size()[1];
    let mut free_from = plot.x;
    for hour in HOURS {
        let label = format!("{hour}h");
        let [wide, _] = canvas.measure_text(&label, HOUR);
        let x = inside(plot, place_in(plot, hour.into(), 0.0)[0], wide);
        if x - wide / 2.0 >= free_from {
            canvas.text(label, [x, bottom], HOUR, muted);
            free_from = x + wide / 2.0 + 8.0;
        }
    }
}

fn draw_water(canvas: &mut Canvas, plot: Rect) {
    let hours = (0..=STEPS).map(|step| step as f32 / STEPS as f32 * 24.0);
    let curve = Path::curve(hours.map(|hour| place_in(plot, hour, height_at(hour))));
    let mut water = curve.clone();
    water
        .line_to(place_in(plot, 24.0, 0.0))
        .line_to(place_in(plot, 0.0, 0.0))
        .close();
    let fade = Gradient::new([
        Rgba::new(0x0f, 0x94, 0x88, 130),
        Rgba::new(0x0f, 0x94, 0x88, 10),
    ]);
    canvas.fill(&water, fade);
    canvas.stroke(&curve, Stroke::new(2.5).rounded(), ACCENT);
}

fn draw_mark(canvas: &mut Canvas, plot: Rect, hour: f32) {
    let level = height_at(hour);
    let [x, y] = place_in(plot, hour, level);
    let dot = Path::circle([x, y], 6.0);
    let line = Path::line([[x, plot.y], [x, plot.y + plot.h]]);
    canvas.stroke(&line, Stroke::new(1.0), text_color()());
    canvas.fill(&dot, Rgba::WHITE);
    canvas.stroke(&dot, Stroke::new(3.0), ACCENT);

    let label = format!("{level:.1} m");
    let [wide, tall] = canvas.measure_text(&label, NOW);
    let (wide, tall) = (wide + 12.0, tall + 4.0);
    let middle = [inside(plot, x, wide), y - 11.0 - tall / 2.0];
    let corner = [middle[0] - wide / 2.0, middle[1] - tall / 2.0];
    let tag = Rect::new(corner[0], corner[1], wide, tall);
    canvas.fill(&Path::rounded_rect(tag, 6.0), text_color()());
    canvas.text(label, middle, NOW, card_color()());
}
