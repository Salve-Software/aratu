//! What a thread keeps is of all its apps, or each has its own. One that is new has to say which.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

const OF_THE_THREAD: &[&str] = &[
    "animation.rs NEWEST",
    "background.rs GUARDS",
    "canvas.rs LAST",
    "clock.rs OVERRIDE",
    "description.rs SPARE",
    "environment.rs FONT_OF_WORK",
    "environment.rs KEEPERS",
    "headless.rs MOUNTED",
    "language.rs DIRECTION_IN_TEST",
    "lib.rs LAST_MOUNTED",
    "locale.rs CLOCK_OF_TEST",
    "locale.rs OFFSET_OF_TEST",
    "media.rs SYMBOL_SIZES",
    "network.rs IS_ONLINE",
    "place.rs LAST_TOLD",
    "relative.rs PASSED",
    "retry.rs PAUSES",
    "root.rs CODE_VERSION",
    "root.rs IS_ASKED",
    "root.rs IS_OPENING",
    "root.rs LAST_CODE_VERSION",
    "root.rs NEW_ROOT",
    "root.rs NEW_VERSION",
    "system.rs ANOTHER",
    "system.rs LETTERS",
    "today.rs LAST_TOLD",
    "user.rs IS_AT_WORK_FOR_TEST",
    "user.rs OF_TEST",
    "websocket.rs ACCEPTOR",
    "websocket.rs ENDS_OF_TEST",
    "work.rs FRAMES",
];

const FOR_TESTS: [&str; 3] = ["src/tests", "src/headless/", "src/net/server.rs"];

fn sources(directory: &Path, found: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(directory).expect("a folder").flatten() {
        let path = entry.path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            found.push(path);
        }
    }
}

fn names_in(source: &str) -> Vec<&str> {
    let blocks = source.split("thread_local! {").skip(1);
    let lines = blocks.flat_map(|block| block.lines().take_while(|line| line.trim() != "}"));
    let declared = lines.filter_map(|line| line.trim().split_once("static "));
    let own =
        declared.filter(|(before, line)| before.is_empty() && !line.contains("signal_per_app"));
    own.filter_map(|(_, line)| Some(line.split_once(':')?.0))
        .collect()
}

#[test]
fn what_a_thread_keeps_is_of_all_its_apps_or_each_has_its_own() {
    let mut files = Vec::new();
    sources(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
    let mut of_the_thread = BTreeSet::new();
    for file in files {
        let path = file.to_string_lossy();
        if FOR_TESTS.iter().any(|folder| path.contains(folder)) {
            continue;
        }
        let source = fs::read_to_string(&file).expect("a source");
        let swaps = source.split("fn keep_per_app(").nth(1);
        let swaps = swaps
            .and_then(|rest| rest.split("\n}\n").next())
            .unwrap_or_default();
        for name in names_in(&source)
            .into_iter()
            .filter(|name| !swaps.contains(name))
        {
            let file = file.file_name().unwrap_or_default().to_string_lossy();
            of_the_thread.insert(format!("{file} {name}"));
        }
    }
    let known: BTreeSet<String> = OF_THE_THREAD.iter().map(ToString::to_string).collect();
    let new: Vec<_> = of_the_thread.difference(&known).collect();
    let gone: Vec<_> = known.difference(&of_the_thread).collect();
    assert!(
        new.is_empty(),
        "each app needs its own {new:?} in a `keep_per_app` that `src/apps.rs` calls, or as a \
         `signal_per_app`. What is of all the apps of a thread goes in the list of this test"
    );
    assert!(gone.is_empty(), "{gone:?} are no longer of the thread");
}
