//! Tells when the source of the app is saved.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use notify::event::{EventKind, ModifyKind};
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};

use crate::output::warn;

pub(crate) fn watch(
    directories: &[PathBuf],
    on_save: impl Fn(Vec<PathBuf>) + Send + 'static,
) -> Result<RecommendedWatcher> {
    let watched = directories.to_vec();
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<Event>| {
        let event = match event {
            Ok(event) => event,
            Err(error) => return warn("Unwatched", error),
        };
        if !changes_content(event.kind) {
            return;
        }
        let sources = event.paths.into_iter();
        let sources = sources.filter(|path| is_source(path, &watched));
        let sources: Vec<PathBuf> = sources.collect();
        if !sources.is_empty() {
            on_save(sources);
        }
    })?;
    for directory in directories {
        watcher
            .watch(directory, RecursiveMode::Recursive)
            .with_context(|| format!("cannot watch {}", directory.display()))?;
    }
    Ok(watcher)
}

fn changes_content(kind: EventKind) -> bool {
    match kind {
        EventKind::Create(_) | EventKind::Remove(_) => true,
        EventKind::Modify(kind) => !matches!(kind, ModifyKind::Metadata(_)),
        _ => false,
    }
}

fn is_source(path: &Path, directories: &[PathBuf]) -> bool {
    let is_ignored = |part: &OsStr| {
        let part = part.to_string_lossy();
        part == "target" || part.starts_with('.')
    };
    let is_temporary = |name: &OsStr| {
        let name = name.to_string_lossy();
        name.ends_with('~') || name.ends_with(".tmp") || name.chars().all(|c| c.is_ascii_digit())
    };
    let mut places = (directories.iter()).filter_map(|directory| path.strip_prefix(directory).ok());
    places.any(|place| !place.iter().any(is_ignored))
        && path.extension().is_some()
        && !path.file_name().is_some_and(is_temporary)
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;
    use std::time::Duration;
    use std::{env, fs, process, slice};

    use super::*;

    #[test]
    fn an_app_can_be_in_any_folder() {
        let folder = env::temp_dir().join(format!("aratu-watch-{}", process::id()));
        let app = folder.join(".hidden/target/app");
        for part in ["src", "target"] {
            fs::create_dir_all(app.join(part)).expect("a folder");
        }
        let (saved, files) = channel();
        let watcher = watch(slice::from_ref(&app), move |files| {
            let _ = saved.send(files);
        });
        let _watcher = watcher.expect("a folder that can be watched");
        fs::write(app.join("target/app.d"), "").expect("a file of a build");
        fs::write(app.join("src/lib.rs"), "").expect("a source");
        let files = files.recv_timeout(Duration::from_secs(10));
        let _ = fs::remove_dir_all(&folder);
        assert_eq!(files.expect("a saved source"), [app.join("src/lib.rs")]);
    }

    #[test]
    fn builds_and_temporary_files_are_not_sources() {
        let directories = ["/app", "/app/.parts/chart"].map(PathBuf::from);
        let is_source = |file| is_source(Path::new(file), &directories);
        let sources = [
            "/app/src/lib.rs",
            "/app/Cargo.toml",
            "/app/assets/logo.svg",
            "/app/.parts/chart/src/lib.rs",
        ];
        for source in sources {
            assert!(is_source(source), "{source}");
        }
        let others = [
            "/app/target/aratu/debug/app.d",
            "/app/.git/index.lock",
            "/app/src/.lib.rs.swp",
            "/app/src/lib.rs~",
            "/app/src/4913",
            "/app/src",
            "/app/.copies/app/src/lib.rs",
            "/app/.parts/chart/target/chart.d",
        ];
        for other in others {
            assert!(!is_source(other), "{other}");
        }
    }
}
