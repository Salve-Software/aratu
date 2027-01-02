//! Where the updates of an app are, which it has to know before the system tells it anything.

#[cfg(not(target_os = "android"))]
use std::env;
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use aratu_patch::digits_of;

use crate::state::State;

const STATE: &str = "state";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Disk(PathBuf);

impl Disk {
    pub(crate) fn of(app: &str, build: &[u8]) -> Option<Self> {
        let builds = folder_of(app)?.join("aratu-updates");
        Some(Self(builds.join(digits_of(build))))
    }

    #[cfg(test)]
    pub(crate) fn at(folder: PathBuf) -> Self {
        Self(folder)
    }

    fn patch(&self, number: u32) -> PathBuf {
        self.0.join(format!("{number}.patch"))
    }

    pub(crate) fn state(&self) -> Option<State> {
        let text = fs::read_to_string(self.0.join(STATE)).ok()?;
        Some(State::from_text(&text))
    }

    pub(crate) fn change<R>(&self, change: impl FnOnce(&mut State) -> R) -> io::Result<R> {
        static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());
        let _turn = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
        let before = self.state().unwrap_or_default();
        let mut state = before.clone();
        let returned = change(&mut state);
        if state != before {
            self.keep(&state)?;
        }
        Ok(returned)
    }

    // One that is only half written would be another one.
    fn keep(&self, state: &State) -> io::Result<()> {
        fs::create_dir_all(&self.0)?;
        let new = self.0.join("state.new");
        fs::write(&new, state.to_text())?;
        fs::rename(new, self.0.join(STATE))
    }

    pub(crate) fn read_patch(&self, number: u32) -> io::Result<Vec<u8>> {
        fs::read(self.patch(number))
    }

    pub(crate) fn keep_patch(&self, number: u32, signed: &[u8]) -> io::Result<()> {
        fs::create_dir_all(&self.0)?;
        let mut file = File::create(self.patch(number))?;
        file.write_all(signed)?;
        file.sync_all()
    }

    pub(crate) fn tidy(&self, needed: &[Option<u32>]) {
        let needed = needed.iter().flatten().map(|number| self.patch(*number));
        let needed: Vec<PathBuf> = needed.collect();
        let is_old = |file: &Path| {
            let is_patch = file
                .extension()
                .is_some_and(|extension| extension == "patch");
            is_patch && !needed.iter().any(|other| other == file)
        };
        for file in inside(&self.0).filter(|file| is_old(file)) {
            let _ = fs::remove_file(file);
        }
        let around = self.0.parent().map(inside).into_iter().flatten();
        for folder in around.filter(|folder| *folder != self.0) {
            let _ = fs::remove_dir_all(folder);
        }
    }

    #[cfg(test)]
    pub(crate) fn remove(&self) {
        fs::remove_dir_all(&self.0).expect("the folder of a test");
    }
}

fn inside(folder: &Path) -> impl Iterator<Item = PathBuf> + use<> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten();
    entries.map(|entry| entry.path())
}

#[cfg(target_os = "ios")]
fn folder_of(app: &str) -> Option<PathBuf> {
    Some(env::home_dir()?.join("Library").join(app))
}

#[cfg(target_os = "macos")]
fn folder_of(app: &str) -> Option<PathBuf> {
    let support = env::home_dir()?.join("Library/Application Support");
    Some(support.join(app))
}

// The folder of the app is of the user of the phone, who is in the number that the system gave the app.
#[cfg(target_os = "android")]
fn folder_of(app: &str) -> Option<PathBuf> {
    use std::os::unix::fs::MetadataExt;
    const APPS_OF_A_USER: u32 = 100_000;
    let user = fs::metadata("/proc/self").ok()?.uid() / APPS_OF_A_USER;
    let folder = PathBuf::from(format!("/data/user/{user}/{app}"));
    folder.is_dir().then(|| folder.join("no_backup"))
}

#[cfg(not(any(target_vendor = "apple", target_os = "android")))]
fn folder_of(app: &str) -> Option<PathBuf> {
    Some(env::home_dir()?.join(".local/state").join(app))
}

#[cfg(test)]
mod tests {
    use std::env;

    use super::*;

    #[test]
    fn only_what_a_start_needs_stays() {
        let folder = env::temp_dir().join(format!("aratu-updates-{}", std::process::id()));
        let (disk, other) = (Disk::at(folder.join("new")), Disk::at(folder.join("old")));
        assert_eq!(disk.state(), None);
        for number in 1..4 {
            disk.keep_patch(number, b"a patch").expect("room");
        }
        other.keep_patch(9, b"for the last version").expect("room");
        let installed = disk.change(|state| state.install(Some(3)));
        installed.expect("room");
        disk.tidy(&[Some(2), None, Some(3)]);
        let kept = disk.state().and_then(|state| state.installed);
        assert_eq!(kept, Some(3));
        let is_there = |number: u32| disk.read_patch(number).is_ok();
        assert_eq!([1, 2, 3].map(is_there), [false, true, true]);
        assert!(other.read_patch(9).is_err());
        fs::remove_dir_all(folder).expect("the folder of this test");
    }
}
