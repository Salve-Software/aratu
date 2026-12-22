//! Runs the browser in a window, or on the simulator; with `--auto` a sheet comes and goes over it.

use std::process::ExitCode;

use browser::Browser;

fn main() -> ExitCode {
    let is_auto = std::env::args().any(|flag| flag == "--auto");
    let address = std::env::args().find(|flag| flag.contains("://"));
    let root = move || {
        let browser = Browser::at_home();
        if let Some(address) = address {
            browser.page.load(address);
        }
        if is_auto {
            browser::go_through(browser);
        }
        browser::screen(browser)
    };
    match aratu_ui::run(browser::config(), root) {
        Ok(_) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("browser: {error}");
            ExitCode::FAILURE
        }
    }
}
