//! What the app gives its widgets to show, in files that both can read.

use std::ffi::OsString;
use std::path::PathBuf;
use std::sync::LazyLock;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};
use std::{fs, io, thread};

use aratu_ui::{folder_of_test, is_unseen};
use serde::Serialize;
use serde::de::DeserializeOwned;

use crate::platform;

// What a field gives with each letter is drawn twice in a second at most.
const PAUSE: Duration = Duration::from_millis(500);

struct Given {
    name: String,
    text: Vec<u8>,
}

static WRITER: LazyLock<Sender<Given>> = LazyLock::new(|| {
    let (sender, all) = channel();
    let writer = thread::Builder::new().name("aratu-widgets-data".into());
    let writer = writer.spawn(move || write_all(&all));
    writer.expect("a thread");
    sender
});

/// Gives the widgets something to show, under a name that `get` finds it by, and has the phone draw them again if it is
/// another one than before. A push message or a `refresh` can do that while the app is closed.
pub fn put<T: Serialize + ?Sized>(name: &str, value: &T) {
    let name = name.to_owned();
    let given = match serde_json::to_vec(value) {
        Ok(text) => Given { name, text },
        Err(error) => return eprintln!("the widgets do not get {name:?}: {error}"),
    };
    if folder_of_test().is_some() {
        given.write_if_new();
    } else if is_unseen() {
        if given.write_if_new() {
            platform::draw_again();
        }
    } else if cfg!(any(target_os = "ios", target_os = "android")) {
        let _ = WRITER.send(given);
    }
}

/// Returns what the app gave last under this name, or `None` before that. A field that is new in `T` needs
/// `#[serde(default)]`.
pub fn get<T: DeserializeOwned>(name: &str) -> Option<T> {
    let text = fs::read(file_of(name)?).ok()?;
    match serde_json::from_slice(&text) {
        Ok(value) => Some(value),
        Err(error) => {
            eprintln!("what the widgets have for {name:?} cannot be read: {error}");
            None
        }
    }
}

fn folder() -> Option<PathBuf> {
    let folder = folder_of_test().or_else(platform::shared_folder)?;
    Some(folder.join("widgets"))
}

fn file_of(name: &str) -> Option<PathBuf> {
    let is_plain = |letter: char| letter.is_alphanumeric() || " -_".contains(letter);
    let name = name.replace(|letter| !is_plain(letter), "_");
    Some(folder()?.join(name).with_extension("json"))
}

pub(crate) struct Taken(Vec<(OsString, Vec<u8>)>);

impl Taken {
    pub(crate) fn from_test() -> Self {
        let folder = folder_of_test().and_then(|_| folder());
        let files = folder.and_then(|folder| fs::read_dir(folder).ok());
        let files = files.into_iter().flatten().flatten();
        let read = files.filter_map(|file| Some((file.file_name(), fs::read(file.path()).ok()?)));
        Self(read.collect())
    }

    pub(crate) fn give(self) {
        let Some(folder) = folder().filter(|_| !self.0.is_empty()) else {
            return;
        };
        fs::create_dir_all(&folder).expect("the disk of a test");
        for (name, text) in self.0 {
            fs::write(folder.join(name), text).expect("the disk of a test");
        }
    }
}

fn write_all(all: &Receiver<Given>) {
    while let Ok(first) = all.recv() {
        let mut is_new = first.write_if_new();
        let end = Instant::now() + PAUSE;
        while let Ok(next) = all.recv_timeout(end.saturating_duration_since(Instant::now())) {
            is_new |= next.write_if_new();
        }
        if is_new {
            platform::draw_again();
        }
    }
}

impl Given {
    fn write_if_new(&self) -> bool {
        let written = self.write_file();
        written.unwrap_or_else(|error| {
            eprintln!("the widgets do not get {:?}: {error}", self.name);
            false
        })
    }

    // A widget reads the old file or the new one, and never a half.
    fn write_file(&self) -> io::Result<bool> {
        let no_folder = || io::Error::other("there is no folder that both can read");
        let file = file_of(&self.name).ok_or_else(no_folder)?;
        if fs::read(&file).is_ok_and(|before| before == self.text) {
            return Ok(false);
        }
        fs::create_dir_all(file.parent().unwrap_or(&file))?;
        let part = file.with_extension("part");
        fs::write(&part, &self.text)?;
        fs::rename(part, file)?;
        Ok(true)
    }
}
