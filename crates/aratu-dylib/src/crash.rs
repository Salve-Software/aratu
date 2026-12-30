//! What the tool is told of a panic in the code of the framework, for a report to who makes it.

use std::backtrace::Backtrace;
use std::panic::PanicHookInfo;

use aratu_dev::Crash;

const OWN_PLACE: &str = "aratu-dylib/src/crash.rs";
const OWN_NAMES: [&str; 2] = ["aratu", "<aratu"];
const HOW_A_PANIC_BEGINS: [&str; 2] = ["panicking", "begin_unwind"];
const LETTERS_OF_HASH: usize = 17;
const MOST_CALLS: usize = 20;
const OTHERS: &str = "…";

pub(crate) fn crash_of(told: &PanicHookInfo<'_>) -> Option<Crash> {
    let location = told.location()?;
    let place = place_in_the_framework(location.file())?;
    Some(Crash {
        said: told.payload_as_str().unwrap_or("no text").to_owned(),
        place: format!("{place}:{}", location.line()),
        calls: calls_in(&Backtrace::force_capture().to_string()),
    })
}

// Cargo puts all of the framework in one folder, wherever that is.
fn place_in_the_framework(file: &str) -> Option<String> {
    let [own, file] = [file!(), file].map(|file| file.replace('\\', "/"));
    let folder = own.strip_suffix(OWN_PLACE)?;
    file.strip_prefix(folder).map(str::to_owned)
}

// The names of an app are nobody else's business.
fn calls_in(backtrace: &str) -> String {
    let names: Vec<&str> = backtrace.lines().filter_map(name_in).collect();
    let is_of_the_panic = |name: &&str| HOW_A_PANIC_BEGINS.iter().any(|word| name.contains(word));
    let first = names.iter().rposition(is_of_the_panic);
    let mut calls: Vec<String> = Vec::new();
    for name in &names[first.map_or(0, |at| at + 1)..] {
        let is_own = OWN_NAMES.iter().any(|own| name.starts_with(own));
        let shown = if is_own {
            without_types_it_was_made_for(name)
        } else {
            OTHERS.to_owned()
        };
        if calls.last().is_none_or(|last| *last != shown) {
            calls.push(shown);
        }
    }
    calls.truncate(MOST_CALLS);
    calls.join("\n")
}

fn name_in(line: &str) -> Option<&str> {
    let (number, name) = line.trim_start().split_once(": ")?;
    number.parse::<u32>().ok()?;
    let (start, hash) = name.split_at_checked(name.len().saturating_sub(LETTERS_OF_HASH + 2))?;
    let is_hash =
        hash.starts_with("::h") && hash[3..].chars().all(|letter| letter.is_ascii_hexdigit());
    Some(if is_hash { start } else { name })
}

fn without_types_it_was_made_for(name: &str) -> String {
    let mut depth = 0;
    let mut shown = String::new();
    for (at, letter) in name.char_indices() {
        let is_of_an_arrow = letter == '>' && name[..at].ends_with('-');
        match letter {
            '<' if at > 0 => depth += 1,
            '>' if depth > 0 && !is_of_an_arrow => depth -= 1,
            _ if depth == 0 => shown.push(letter),
            _ => {}
        }
    }
    shown
        .replace("::::", "::")
        .trim_end_matches("::")
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_sources_of_the_framework_are_its_own() {
        let own = file!().replace(OWN_PLACE, "aratu-ui/src/list.rs");
        let place = place_in_the_framework(&own);
        assert_eq!(place.as_deref(), Some("aratu-ui/src/list.rs"));
        for other in [
            "/home/ana/boats/src/lib.rs",
            "src/lib.rs",
            "/rustc/1/library/core/src/cell.rs",
        ] {
            assert_eq!(place_in_the_framework(other), None, "{other}");
        }
    }

    #[test]
    fn the_calls_have_no_name_of_the_app() {
        let backtrace = "\
   0: std::backtrace::Backtrace::force_capture
   1: aratu_dylib::crash::crash_of::h0123456789abcdef
   2: std::panicking::rust_panic_with_hook
             at /rustc/1/library/std/src/panicking.rs:1:2
   3: core::panicking::panic_bounds_check
   4: aratu_ui::list::measure::h0123456789abcdef
             at /home/ana/aratu/crates/aratu-ui/src/list.rs:12:5
   5: core::ops::function::FnOnce::call_once
   6: aratu_ui::list_of::<boats::Harbor, fn(u8) -> boats::Boat>::{closure#0}
   7: boats::harbor::screen::{{closure}}
   8: <boats::Boat as core::fmt::Debug>::fmt
   9: <aratu_ui::root::Root>::mount";
        let shown = [
            "aratu_ui::list::measure",
            "…",
            "aratu_ui::list_of::{closure#0}",
            "…",
            "<aratu_ui::root::Root>::mount",
        ];
        assert_eq!(calls_in(backtrace).lines().collect::<Vec<_>>(), shown);
    }
}
