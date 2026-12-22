//! The Aratu app of xplat-benchmarks, driven by the harness of that suite.

mod data;
mod driver;
mod harness;
mod screen;

use aratu_shell::{Config, Error, Report};
use aratu_ui::{on_link, signal};

use driver::Driver;
use screen::{BACKGROUND, Board, screen};

/// Runs the app, which does what `initial_link` or the link the system opens it with says.
pub fn run(config: Config, initial_link: Option<String>) -> Result<Report, Error> {
    let config = Config {
        title: "Aratu: xplat-benchmarks".into(),
        size: (402.0, 874.0),
        background: BACKGROUND,
        ..config
    };
    let board = Board::new();
    let pending_link = signal(initial_link);
    let mut driver = Driver::new(board);
    let mut has_drawn = false;
    let root = move || {
        on_link(move |link| pending_link.set(Some(link.to_owned())));
        screen(board)
    };
    aratu_ui::run_with(config, root, move |tick| {
        if !std::mem::replace(&mut has_drawn, true) {
            return true;
        }
        if let Some(link) = pending_link.get_untracked() {
            pending_link.set(None);
            driver.open(&link);
        }
        driver.frame(tick)
    })
}

aratu_shell::android_main!(|| run(Config::default(), None));
