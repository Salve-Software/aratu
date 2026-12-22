//! The app of xplat-benchmarks in Aratu: its scenarios, and the harness's way through them.

mod data;
mod driver;
mod harness;
mod screen;

use aratu_shell::{Config, Error, Report};
use aratu_ui::{on_link, signal};

use driver::Driver;
use screen::{BACKGROUND, Board, screen};

/// Runs the app, which does what `opened_with` or the link the system opens it with says.
pub fn run(config: Config, opened_with: Option<String>) -> Result<Report, Error> {
    let config = Config {
        title: "Aratu: xplat-benchmarks".into(),
        size: (402.0, 874.0),
        background: BACKGROUND,
        ..config
    };
    let board = Board::new();
    let link = signal(opened_with);
    let mut driver = Driver::new(board);
    let mut is_drawn = false;
    let root = move || {
        on_link(move |opened| link.set(Some(opened.to_owned())));
        screen(board)
    };
    aratu_ui::run_with(config, root, move |tick| {
        if !std::mem::replace(&mut is_drawn, true) {
            return true;
        }
        if let Some(asked) = link.get_untracked() {
            link.set(None);
            driver.open(&asked);
        }
        driver.frame(tick)
    })
}

aratu_shell::android_main!(|| run(Config::default(), None));
