//! Starter.

#[cfg(test)]
mod tests;
mod welcome;

use aratu::prelude::*;

aratu::main!(run);

pub fn run() -> Result<(), Error> {
    let config = Config {
        title: "Starter".into(),
        size: (420.0, 800.0),
        languages: aratu::languages!(),
        background: Rgba::hex(0xffbd3a),
        dark_background: Some(Rgba::hex(0x560d12)),
        ..Theme::default().config()
    };
    aratu::run(config, app)
}

fn app() -> Element {
    welcome::screen("Starter")
}
