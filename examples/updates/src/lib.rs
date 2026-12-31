//! An app that takes updates without a store: it says which one it runs with, and which one it has from its next start.

#[cfg(test)]
mod tests;

use std::time::Duration;
use std::{panic, process};

use aratu::components::{Theme, body, button, caption, card, page};
use aratu::{Config, Element, Error, after, effect, signal, spawn, system, updates};
use support::Arguments;

// `UPDATE_SAYS="High water at noon" aratu patch android` makes an update that says something else.
const SAID: &str = match option_env!("UPDATE_SAYS") {
    Some(said) => said,
    None => "Low water at six",
};
const SOON: Duration = Duration::from_secs(1);
const PANICS: &str = "It panics";
const ENDS: &str = "It ends";

/// Runs the example with the options of a command line.
pub fn run(arguments: Arguments) -> Result<(), Error> {
    let options = arguments.finish("");
    let config = Config {
        title: "Aratu: updates".into(),
        size: (420.0, 640.0),
        ..Theme::default().config()
    };
    println!("says {SAID:?} and runs with {:?}", updates::running());
    if SAID == PANICS {
        panic::set_hook(Box::new(|told| {
            eprintln!("{told}");
            break_down()
        }));
    }
    system::on_crash(|crash| async move {
        println!("{crash}");
        true
    });
    options.run(config, app)
}

// A Mac shows a window for each app that breaks in a simulator, and none for one that ends.
fn break_down() -> ! {
    if cfg!(target_os = "ios") {
        process::exit(1)
    }
    process::abort()
}

fn app() -> Element {
    let asked = signal(None);
    let look = move || {
        spawn(async move { asked.set(Some(updates::look().await)) });
    };
    effect(|| println!("waits for {:?}", updates::waiting()));
    if SAID == PANICS {
        after(SOON, || panic!("this update breaks the app"));
    }
    if SAID == ENDS {
        after(SOON, || break_down());
    }
    let runs = || match updates::running() {
        Some(number) => format!("This is update {number}."),
        None => "This is the app as the store gave it out.".into(),
    };
    let waits = || match updates::waiting() {
        Some(number) => format!("Update {number} is there from the next start on."),
        None => "Nothing newer is there.".into(),
    };
    let answered = move || match asked.get() {
        Some(Err(error)) => format!("{error}."),
        _ => String::new(),
    };
    page("Updates")
        .child(card().child(body(SAID)).child(caption(runs())))
        .child(card().child(body(waits)).child(caption(answered)))
        .child(button("Look now").on_tap(look))
        .into()
}

aratu::main!(|| run(Arguments::from_script(option_env!("ARATU_SCRIPT"))));
