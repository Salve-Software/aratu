//! Tells when the source of the app is saved.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use notify::event::{EventKind, ModifyKind};
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};

pub(crate) fn watch(
    directories: &[PathBuf],
    on_save: impl Fn(Vec<PathBuf>) + Send + 'static,
) -> Result<RecommendedWatcher> {
    let mut watcher = notify::recommended_watcher(move |event: notify::Result<Event>| {
        let Ok(event) = event else { return };
        if !changes_content(event.kind) {
            return;
        }
        let sources = event.paths.into_iter().filter(|path| is_source(path));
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

fn is_source(path: &Path) -> bool {
    let is_ignored = |part: &OsStr| {
        let part = part.to_string_lossy();
        part == "target" || part.starts_with('.')
    };
    let is_temporary = |name: &OsStr| {
        let name = name.to_string_lossy();
        name.ends_with('~') || name.ends_with(".tmp") || name.chars().all(|c| c.is_ascii_digit())
    };
    !path.iter().any(is_ignored)
        && path.extension().is_some()
        && !path.file_name().is_some_and(is_temporary)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_and_temporary_files_are_not_sources() {
        for source in ["/app/src/lib.rs", "/app/Cargo.toml", "/app/assets/logo.svg"] {
            assert!(is_source(Path::new(source)), "{source}");
        }
        let others = [
            "/app/target/aratu/debug/app.d",
            "/app/.git/index.lock",
            "/app/src/.lib.rs.swp",
            "/app/src/lib.rs~",
            "/app/src/4913",
            "/app/src",
        ];
        for other in others {
            assert!(!is_source(Path::new(other)), "{other}");
        }
    }
}
