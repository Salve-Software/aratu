//! Runs the app with the link in its arguments or in the environment, as the harness starts it.

use std::process::ExitCode;

use aratu_shell::Config;

fn main() -> ExitCode {
    let link = std::env::args().nth(1);
    let link = link.or_else(|| std::env::var("XPLATBENCH_URL").ok());
    match xplat_bench::run(Config::default(), link) {
        Ok(_) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("xplat-bench: {error}");
            ExitCode::FAILURE
        }
    }
}
