//! An app that takes updates without a store: it says which one it runs with, which one waits, and takes that at once.

#[cfg(test)]
mod tests;

use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;
use std::{panic, process};

use aratu::components::{Theme, body, button, caption, card, page};
use aratu::system::persisted;
use aratu::{Config, Element, Error, after, effect, saved, signal, spawn, system, updates};
use serde::{Deserialize, Serialize};
use support::Arguments;

// `UPDATE_SAYS="High water at noon" aratu patch android` makes an update that says something else.
const SAID: &str = match option_env!("UPDATE_SAYS") {
    Some(said) => said,
    None => "Low water at six",
};
const SOON: Duration = Duration::from_secs(1);
const PANICS: &str = "It panics";
const ENDS: &str = "It ends";
const KEEPS_ANOTHER_FORM: &str = "It forgets";
const TAKES_THE_NEXT: &str = "It hurries";

static TIMES_OF_THIS_VERSION: AtomicU32 = AtomicU32::new(0);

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

#[derive(Default, Serialize, Deserialize)]
struct Starts {
    count: u32,
}

fn count_this_start() -> u32 {
    if SAID == KEEPS_ANOTHER_FORM {
        let starts = persisted("starts", Starts::default());
        starts.update(|starts| starts.count += 1);
        return starts.with_untracked(|starts| starts.count);
    }
    let starts = persisted("starts", 0);
    starts.update(|starts| *starts += 1);
    starts.get_untracked()
}

fn count_since_it_opened() -> [u32; 2] {
    let times = saved("times", 0);
    times.update(|times| *times += 1);
    let of_this_version = TIMES_OF_THIS_VERSION.fetch_add(1, Ordering::Relaxed) + 1;
    [times.get_untracked(), of_this_version]
}

fn app() -> Element {
    let asked = signal(None);
    let starts = format!("It was opened {} times.", count_this_start());
    let [times, of_this_version] = count_since_it_opened();
    println!("begins for time {times} since it opened, and {of_this_version} of this version");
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
    if SAID == TAKES_THE_NEXT {
        effect(|| updates::waiting().is_some() && updates::apply_now());
    }
    let runs = || match updates::running() {
        Some(number) => format!("This is update {number}."),
        None => "This is the app as the store gave it out.".into(),
    };
    let waits = || match updates::waiting() {
        Some(number) => format!("Update {number} is there from the next start on, or now."),
        None => "Nothing newer is there.".into(),
    };
    let answered = move || match asked.get() {
        Some(Err(error)) => format!("{error}."),
        _ => String::new(),
    };
    page("Updates")
        .child(
            card()
                .child(body(SAID))
                .child(caption(runs()))
                .child(caption(starts)),
        )
        .child(card().child(body(waits)).child(caption(answered)))
        .child(button("Look now").on_tap(look))
        .child(
            button("Take it now")
                .on_tap(updates::apply_now)
                .disabled(|| updates::waiting().is_none()),
        )
        .into()
}

aratu::main!(|| run(Arguments::from_script(option_env!("ARATU_SCRIPT"))));
