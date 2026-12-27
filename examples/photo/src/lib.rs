//! A generated chart and photos, one per page, to zoom with a pinch or a double tap.

mod chart;
#[cfg(test)]
mod tests;

use std::path::PathBuf;

use aratu::{
    Config, Element, Error, Fit, ImageSource, Insets, Rgba, Signal, column, horizontal_scroll,
    image, safe_area, signal, text,
};
use support::Arguments;

const USAGE: &str = "\
  --file PATH      show this photo instead of the chart; repeat it to add pages";

const BACKGROUND: Rgba = Rgba::hex(0x0b1620);
const TEXT_COLOR: Rgba = Rgba::hex(0xcfe3ea);
const LEGEND_COLOR: Rgba = Rgba::new(11, 22, 32, 200);
const MAX_ZOOM: f32 = 6.0;

/// Runs the example with the options of a command line.
pub fn run(mut arguments: Arguments) -> Result<(), Error> {
    let files: Vec<PathBuf> = std::iter::from_fn(|| arguments.option("--file")).collect();
    let options = arguments.finish(USAGE);
    let pictures = if files.is_empty() {
        vec![chart::draw().into()]
    } else {
        files.into_iter().map(ImageSource::File).collect()
    };
    if !options.auto {
        return options.run(config(), || screen(pictures, None));
    }
    let zoom = signal(1.0);
    options.run_with(
        config(),
        move || screen(pictures, Some(zoom)),
        move |tick| {
            zoom.set(2.5 - 1.5 * (tick.time.as_secs_f32() * 2.0).cos());
            true
        },
    )
}

fn config() -> Config {
    Config {
        title: "Aratu: photo".into(),
        size: (420.0, 760.0),
        background: BACKGROUND,
        ..Config::default()
    }
}

fn legend() -> Element {
    let title = text("Mangrove at low tide")
        .font_size(20.0)
        .bold()
        .color(TEXT_COLOR);
    let scale = text("A line every half metre")
        .font_size(13.0)
        .color(TEXT_COLOR);
    let card = column()
        .padding(12.0)
        .gap(2.0)
        .radius(10.0)
        .background(LEGEND_COLOR)
        .child(title)
        .child(scale);
    column().absolute().inset(0.0).center().child(card)
}

fn picture(source: ImageSource, zoom: Option<Signal<f32>>) -> Element {
    let is_chart = matches!(source, ImageSource::Pixels(_));
    let label = if is_chart {
        "A chart of the mangrove"
    } else {
        "A photo"
    };
    let image = image(source)
        .fit(Fit::Contain)
        .flex(1.0)
        .accessibility_label(label);
    let content = if is_chart {
        column().flex(1.0).child(image).child(legend())
    } else {
        image
    };
    match zoom {
        Some(zoom) => content.scale(zoom),
        None => content.zoomable(MAX_ZOOM),
    }
}

fn screen(pictures: Vec<ImageSource>, zoom: Option<Signal<f32>>) -> Element {
    let (pages, hint) = if pictures.len() > 1 {
        (
            horizontal_scroll().paged().fill(),
            "Swipe, pinch or tap twice",
        )
    } else {
        (column().fill(), "Pinch, drag or tap twice")
    };
    let pictures = pictures
        .into_iter()
        .map(move |source| column().fill().shrink(0.0).child(picture(source, zoom)));
    let hint = text(hint)
        .font_size(14.0)
        .color(TEXT_COLOR)
        .padding_edges(Insets::vertical(4.0) + Insets::horizontal(8.0))
        .radius(8.0)
        .background(LEGEND_COLOR)
        .absolute()
        .bottom(|| safe_area().bottom + 12.0)
        .left(|| safe_area().left + 12.0);
    column()
        .fill()
        .background(BACKGROUND)
        .padding_edges(|| Insets {
            top: 0.0,
            bottom: 0.0,
            ..safe_area()
        })
        .child(pages.children(pictures))
        .child(hint)
}

aratu::main!(|| run(Arguments::from_script(option_env!("ARATU_SCRIPT"))));
