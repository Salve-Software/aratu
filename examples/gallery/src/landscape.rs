//! Landscapes drawn as SVG: a sky, a sun and three rows of hills, other ones for each number.

use std::fmt::Write;

use aratu::ImageSource;

pub(crate) const WIDTH: f32 = 400.0;
pub(crate) const HEIGHT: f32 = 300.0;
const STEP: f32 = 20.0;

struct Palette {
    sky: [&'static str; 2],
    sun: &'static str,
    hills: [&'static str; 3],
}

const PALETTES: [Palette; 5] = [
    Palette {
        sky: ["#1e3a5f", "#f2a65a"],
        sun: "#ffe8b8",
        hills: ["#7c5c78", "#4f3f63", "#2a2745"],
    },
    Palette {
        sky: ["#7ec8e3", "#eaf6f6"],
        sun: "#fff6d5",
        hills: ["#8fb996", "#5a8f69", "#2f5d50"],
    },
    Palette {
        sky: ["#2b2d42", "#8d99ae"],
        sun: "#edf2f4",
        hills: ["#5c677d", "#3d4a63", "#1d2438"],
    },
    Palette {
        sky: ["#f7b2bd", "#fde8e4"],
        sun: "#ffffff",
        hills: ["#c9ada7", "#9a8c98", "#4a4e69"],
    },
    Palette {
        sky: ["#ffb703", "#fff1c9"],
        sun: "#fb8500",
        hills: ["#c08552", "#8c5e3c", "#4b2e1e"],
    },
];

pub(crate) fn draw(number: usize) -> ImageSource {
    let palette = &PALETTES[number % PALETTES.len()];
    let seed = number as f32 * 1.7;
    let [top, bottom] = palette.sky;
    let (x, y) = (200.0 + 130.0 * seed.sin(), 90.0 + 40.0 * (seed * 2.3).cos());
    let mut svg = format!(
        "<svg viewBox='0 0 {WIDTH} {HEIGHT}'>\
         <defs><linearGradient id='sky' x1='0' y1='0' x2='0' y2='1'>\
         <stop offset='0' stop-color='{top}'/><stop offset='1' stop-color='{bottom}'/>\
         </linearGradient></defs>\
         <path d='M0 0H{WIDTH}V{HEIGHT}H0z' fill='url(#sky)'/>\
         <circle cx='{x:.0}' cy='{y:.0}' r='26' fill='{}'/>",
        palette.sun
    );
    for (row, color) in palette.hills.iter().enumerate() {
        let hills = hills(seed + row as f32 * 2.1, 150.0 + row as f32 * 45.0);
        let _ = write!(svg, "<path d='{hills}' fill='{color}'/>");
    }
    svg.push_str("</svg>");
    ImageSource::Bytes(svg.into_bytes().into())
}

fn hills(phase: f32, height: f32) -> String {
    let mut path = format!("M0 {HEIGHT}");
    let steps = (WIDTH / STEP) as usize;
    for x in (0..=steps).map(|step| step as f32 * STEP) {
        let wave = (x * 0.013 + phase).sin() * 28.0 + (x * 0.041 + phase * 2.0).sin() * 9.0;
        let _ = write!(path, "L{x:.0} {:.1}", height + wave);
    }
    let _ = write!(path, "L{WIDTH} {HEIGHT}z");
    path
}
