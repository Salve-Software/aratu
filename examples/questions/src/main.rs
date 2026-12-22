//! Runs the questions in a window, or on the simulator; with `--auto` they open by themselves.

use std::process::ExitCode;

use aratu_ui::signal;

fn main() -> ExitCode {
    let is_auto = std::env::args().any(|flag| flag == "--auto");
    let root = move || {
        let opened = signal(None);
        if is_auto {
            questions::go_through(opened, 1);
        }
        questions::screen(opened)
    };
    match aratu_ui::run(questions::config(), root) {
        Ok(_) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("questions: {error}");
            ExitCode::FAILURE
        }
    }
}
