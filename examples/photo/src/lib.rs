//! A chart of a mangrove drawn by the app and named over it, and photos, a page each, to enlarge.

#[cfg(test)]
mod tests;

use aratu_ui::{
    Element, Fit, Image, ImageSource, Insets, Rgba, Signal, column, horizontal_scroll, image,
    safe_area, text,
};

pub const BACKGROUND: Rgba = Rgba::hex(0x0b1620);
const INK: Rgba = Rgba::hex(0xcfe3ea);
const CARD: Rgba = Rgba::new(11, 22, 32, 200);
const WIDTH: u32 = 1536;
const HEIGHT: u32 = 2048;
/// How many times as large as it fits the chart gets, and how many points wide it is then.
const MOST: f32 = 6.0;
/// Metres from the deepest creek to the highest bank, and between two lines.
const RISE: f32 = 6.0;
const STEP: f32 = 0.5;

const DEEP: [f32; 3] = [16.0, 62.0, 88.0];
const SHALLOW: [f32; 3] = [92.0, 168.0, 176.0];
const MUD: [f32; 3] = [196.0, 178.0, 138.0];
const ROOTS: [f32; 3] = [58.0, 120.0, 84.0];

/// How high the ground is at a place, from 0 to 1: creeks run where waves of a few lengths meet.
fn ground(x: f32, y: f32) -> f32 {
    let bend = (y * 5.0).sin() * 0.35 + (y * 13.0 + x * 3.0).sin() * 0.12;
    let creek = ((x + bend) * 4.0).sin().abs();
    let side = ((y - x * 0.6) * 9.0 + (x * 7.0).sin()).sin().abs();
    let rough = (x * 61.0 + (y * 47.0).sin() * 2.0).sin() * (y * 53.0).cos();
    (creek * 0.62 + side * 0.3 + rough * 0.05 + 0.02).clamp(0.0, 1.0)
}

fn mixed(from: [f32; 3], to: [f32; 3], part: f32) -> [f32; 3] {
    [0, 1, 2].map(|at| from[at] + (to[at] - from[at]) * part.clamp(0.0, 1.0))
}

/// Water by its depth, mud and roots by their height, and a line at each half metre.
fn paint(height: f32) -> [f32; 3] {
    let color = match height {
        water if water < 0.35 => mixed(DEEP, SHALLOW, water / 0.35),
        mud if mud < 0.6 => mixed(MUD, ROOTS, (mud - 0.35) / 0.5),
        roots => mixed(ROOTS, [24.0, 74.0, 58.0], (roots - 0.6) / 0.4),
    };
    let line = (height * RISE / STEP).fract();
    let near = line.min(1.0 - line) * 14.0;
    mixed(color.map(|part| part * 0.72), color, near)
}

pub fn chart() -> Image {
    let mut pixels = Vec::with_capacity((WIDTH * HEIGHT * 4) as usize);
    for row in 0..HEIGHT {
        for at in 0..WIDTH {
            let place = [at, row].map(|side| side as f32 / WIDTH as f32);
            let [red, green, blue] = paint(ground(place[0], place[1])).map(|part| part as u8);
            pixels.extend([red, green, blue, 255]);
        }
    }
    Image::new(WIDTH, HEIGHT, pixels).expect("four bytes for each pixel")
}

/// The name of the chart and what its lines tell, over the middle of it.
fn legend() -> Element {
    let card = column()
        .padding(12.0)
        .gap(2.0)
        .radius(10.0)
        .background(CARD)
        .child(
            text("Mangrove at low tide")
                .font_size(20.0)
                .bold()
                .color(INK),
        )
        .child(text("A line every half metre").font_size(13.0).color(INK));
    column()
        .absolute()
        .top(0.0)
        .right(0.0)
        .bottom(0.0)
        .left(0.0)
        .center()
        .child(card)
}

/// A picture as large as the screen lets it, enlarged by hand, or by `larger` where there is one.
fn picture(source: ImageSource, larger: Option<Signal<f32>>) -> Element {
    let is_chart = matches!(source, ImageSource::Pixels(_));
    let named = match is_chart {
        true => "A chart of the mangrove",
        false => "A photo",
    };
    let picture = image(source)
        .fit(Fit::Contain)
        .grow(1.0)
        .shrink(1.0)
        .accessibility_label(named);
    let shown = match is_chart {
        true => column()
            .grow(1.0)
            .shrink(1.0)
            .child(picture)
            .child(legend()),
        false => picture,
    };
    match larger {
        Some(larger) => shown.scale(move || larger.get()),
        None => shown.zoomable(MOST),
    }
}

/// The pictures, a page each when there are more than one, over a hint of what a finger does.
pub fn screen(pictures: Vec<ImageSource>, larger: Option<Signal<f32>>) -> Element {
    let several = pictures.len() > 1;
    let page = move |source| column().fill().shrink(0.0).child(picture(source, larger));
    let shown = match several {
        true => horizontal_scroll().paged().fill(),
        false => column().fill(),
    };
    let hint = match several {
        true => "Swipe, pinch or tap twice",
        false => "Pinch, drag or tap twice",
    };
    column()
        .fill()
        .background(BACKGROUND)
        .child(shown.children(pictures.into_iter().map(page)))
        .child(
            text(hint)
                .font_size(14.0)
                .color(INK)
                .absolute()
                .bottom(|| safe_area().bottom + 16.0)
                .left(|| safe_area().left + 20.0),
        )
        .padding_edges(|| Insets {
            top: 0.0,
            bottom: 0.0,
            ..safe_area()
        })
}

/// The entry point the `NativeActivity` glue calls, on a thread of its own.
#[cfg(target_os = "android")]
#[expect(
    unsafe_code,
    reason = "the glue finds the entry point by its exported name"
)]
#[unsafe(no_mangle)]
fn android_main(activity: aratu_shell::AndroidApp) {
    let files = activity.external_data_path();
    aratu_shell::set_activity(activity);
    let config = aratu_shell::Config {
        background: BACKGROUND,
        ..aratu_shell::Config::default()
    };
    let read = files.and_then(|files| std::fs::read_dir(files).ok());
    let mut photos: Vec<_> = read
        .into_iter()
        .flatten()
        .flatten()
        .map(|file| file.path())
        .collect();
    photos.sort();
    let mut pictures = vec![chart().into()];
    pictures.extend(photos.into_iter().map(ImageSource::File));
    if let Err(error) = aratu_ui::run(config, || screen(pictures, None)) {
        eprintln!("photo: {error}");
    }
}
