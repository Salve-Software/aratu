use std::fs;
use std::path::PathBuf;
use std::sync::OnceLock;

use aratu_ui::{Headless, note_folder};

use crate::platform;

/// Returns the directory for the files of the app, which backups include.
pub fn data_directory() -> PathBuf {
    static DIRECTORY: OnceLock<PathBuf> = OnceLock::new();
    directory("data", &DIRECTORY, platform::data_directory)
}

/// Returns the directory for files that the system may delete when it needs space.
pub fn cache_directory() -> PathBuf {
    static DIRECTORY: OnceLock<PathBuf> = OnceLock::new();
    directory("cache", &DIRECTORY, platform::cache_directory)
}

fn directory(kind: &str, known: &OnceLock<PathBuf>, find: fn() -> PathBuf) -> PathBuf {
    if Headless::is_running() {
        return created(Headless::directory().join(kind));
    }
    let directory = known.get_or_init(|| created(find()));
    note_folder(kind, directory);
    directory.clone()
}

fn created(directory: PathBuf) -> PathBuf {
    if let Err(error) = fs::create_dir_all(&directory) {
        eprintln!("cannot create {}: {error}", directory.display());
    }
    directory
}

#[cfg(test)]
mod tests {
    use aratu_ui::text;

    use super::*;

    #[test]
    fn an_app_has_two_directories() {
        let (data, cache) = (data_directory(), cache_directory());
        assert_ne!(data, cache);
        for directory in [data, cache] {
            let name = directory.file_name().and_then(|name| name.to_str());
            assert!(name.is_some_and(|name| name.starts_with("aratu_system")));
            fs::remove_dir(directory).expect("an empty directory of this test");
        }
    }

    #[test]
    fn a_headless_app_does_not_touch_those_of_the_user() {
        let app = Headless::new(100.0, 100.0, 1.0, || text("App"));
        let (data, cache) = (data_directory(), cache_directory());
        assert_ne!(data, cache);
        assert!(data.is_dir() && cache.is_dir());
        assert!(data.starts_with(std::env::temp_dir()));
        drop(app);
        assert!(!data.exists() && !cache.exists());
    }
}
