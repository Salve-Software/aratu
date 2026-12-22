//! The Aratu app of nitro-ui-desktop-bench, driven by the runner of that benchmark.

mod driver;
mod protocol;
mod rows;
mod screen;

use std::process::ExitCode;
use std::rc::Rc;

use aratu_shell::Config;
use aratu_ui::Rgba;

use driver::Driver;
use protocol::{Reporter, Settings};
use screen::{Board, HEIGHT, WIDTH};

const ROWS: u32 = 100_000;

fn main() -> ExitCode {
    let rows = Rc::new(rows::rows(ROWS));
    let board = Board::new();
    let title = rows[0].title.to_string();
    let (settings, reporter) = (Settings::from_env(), Reporter::from_env());
    let mut driver = Driver::new(settings, reporter, board.clone(), title, rows.len());
    let config = Config {
        title: "Desktop Bench (aratu)".into(),
        size: (WIDTH, HEIGHT),
        resizable: false,
        background: Rgba::WHITE,
        ..Config::default()
    };
    let root = move || screen::screen(rows, board);
    match aratu_ui::run_with(config, root, move |_| driver.frame()) {
        Ok(_) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("desktop-bench: {error}");
            ExitCode::FAILURE
        }
    }
}
