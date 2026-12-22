//! Runs the search in a window, or on the simulator.

use std::process::ExitCode;

use aratu_ui::signal;

fn main() -> ExitCode {
    match aratu_ui::run(search::config(), || search::screen(signal(String::new()))) {
        Ok(_) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("search: {error}");
            ExitCode::FAILURE
        }
    }
}
