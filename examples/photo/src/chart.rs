//! A generated chart of a mangrove, with its creeks, mud banks and contour lines.

use aratu_ui::Image;

const WIDTH: u32 = 1536;
const HEIGHT: u32 = 2048;
const HEIGHT_RANGE_METRES: f32 = 6.0;
const CONTOUR_METRES: f32 = 0.5;

type Color = [f32; 3];

const DEEP_WATER: Color = [16.0, 62.0, 88.0];
const SHALLOW_WATER: Color = [92.0, 168.0, 176.0];
const MUD: Color = [196.0, 178.0, 138.0];
const ROOTS: Color = [58.0, 120.0, 84.0];
const TREES: Color = [24.0, 74.0, 58.0];

pub(crate) fn draw() -> Image {
    let mut pixels = Vec::with_capacity((WIDTH * HEIGHT * 4) as usize);
    for row in 0..HEIGHT {
        for column in 0..WIDTH {
            let [x, y] = [column, row].map(|side| side as f32 / WIDTH as f32);
            let [red, green, blue] = color_at(height_at(x, y)).map(|channel| channel as u8);
            pixels.extend([red, green, blue, 255]);
        }
    }
    Image::new(WIDTH, HEIGHT, pixels).expect("four bytes per pixel")
}

fn height_at(x: f32, y: f32) -> f32 {
    let bend = (y * 5.0).sin() * 0.35 + (y * 13.0 + x * 3.0).sin() * 0.12;
    let main_creek = ((x + bend) * 4.0).sin().abs();
    let side_creek = ((y - x * 0.6) * 9.0 + (x * 7.0).sin()).sin().abs();
    let noise = (x * 61.0 + (y * 47.0).sin() * 2.0).sin() * (y * 53.0).cos();
    (main_creek * 0.62 + side_creek * 0.3 + noise * 0.05 + 0.02).clamp(0.0, 1.0)
}

fn color_at(height: f32) -> Color {
    let color = match height {
        water if water < 0.35 => mix(DEEP_WATER, SHALLOW_WATER, water / 0.35),
        mud if mud < 0.6 => mix(MUD, ROOTS, (mud - 0.35) / 0.5),
        land => mix(ROOTS, TREES, (land - 0.6) / 0.4),
    };
    let contour = (height * HEIGHT_RANGE_METRES / CONTOUR_METRES).fract();
    let distance = contour.min(1.0 - contour) * 14.0;
    mix(color.map(|channel| channel * 0.72), color, distance)
}

fn mix(from: Color, to: Color, amount: f32) -> Color {
    [0, 1, 2].map(|channel| {
        let difference = to[channel] - from[channel];
        from[channel] + difference * amount.clamp(0.0, 1.0)
    })
}
