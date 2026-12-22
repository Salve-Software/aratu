//! Runs the tasks in a window, or on the simulator; with `--auto` they go by themselves.

use std::process::ExitCode;

use tasks::{Tasks, config, screen, work};

fn main() -> ExitCode {
    let is_auto = std::env::args().any(|flag| flag == "--auto");
    let root = move || {
        let tasks = Tasks::new(if is_auto { 1_000 } else { 9 });
        if is_auto {
            work(tasks, 0);
        }
        screen(tasks)
    };
    match aratu_ui::run(config(), root) {
        Ok(_) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("tasks: {error}");
            ExitCode::FAILURE
        }
    }
}
