//! Elements that the app draws: a chart to read with a finger, rings that fill and a place to sign.

mod rings;
mod signature;
#[cfg(test)]
mod tests;
mod tide;

use std::time::Duration;

use aratu::{
    Config, Element, Error, Insets, Rgba, Role, column, light_dark, row, safe_area, scroll, signal,
    text,
};
use support::{Arguments, script};

const ACCENT: Rgba = Rgba::hex(0x0f9488);
const SCRIPT_INTERVAL: Duration = Duration::from_millis(8);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Script {
    None,
    Read,
    Write,
}

/// Runs the example with the options of a command line.
pub fn run(mut arguments: Arguments) -> Result<(), Error> {
    let writes = arguments.flag("--write");
    let options = arguments.finish("  --write          with --auto, write instead of reading");
    let script = match (options.auto, writes) {
        (false, _) => Script::None,
        (true, false) => Script::Read,
        (true, true) => Script::Write,
    };
    let config = Config {
        title: "Aratu: drawing".into(),
        size: (420.0, 820.0),
        background: Rgba::hex(0xf1f5f4),
        dark_background: Some(Rgba::hex(0x0d1211)),
        ..Config::default()
    };
    options.run(config, move || screen(script))
}

fn screen(script: Script) -> Element {
    let hour = signal(9.5);
    if script == Script::Read {
        script::every(SCRIPT_INTERVAL, move |step| {
            hour.set((step % 960) as f32 / 40.0);
        });
    }
    let content = column()
        .shrink(0.0)
        .gap(16.0)
        .padding_edges(|| safe_area() + Insets::all(16.0))
        .child(tide::card(hour))
        .child(rings::card())
        .child(signature::card(script == Script::Write));
    scroll().fill().child(content)
}

fn card(title: &'static str, beside: impl Into<Element>) -> Element {
    let title = text(title)
        .font_size(18.0)
        .bold()
        .color(text_color())
        .accessibility_role(Role::Header);
    let top = row().center().child(title).child(row().flex(1.0));
    column()
        .gap(12.0)
        .padding(16.0)
        .radius(18.0)
        .background(card_color())
        .child(top.child(beside))
}

fn card_color() -> impl Fn() -> Rgba + Copy {
    light_dark(Rgba::WHITE, Rgba::hex(0x18201e))
}

fn text_color() -> impl Fn() -> Rgba + Copy {
    light_dark(Rgba::hex(0x14201d), Rgba::hex(0xeaf0ee))
}

fn muted_color() -> impl Fn() -> Rgba + Copy {
    light_dark(Rgba::hex(0x5b6b66), Rgba::hex(0x96a5a0))
}

fn line_color() -> impl Fn() -> Rgba + Copy {
    light_dark(Rgba::hex(0xd8dedb), Rgba::hex(0x33403c))
}

aratu::main!(|| run(Arguments::from_script(option_env!("ARATU_SCRIPT"))));
