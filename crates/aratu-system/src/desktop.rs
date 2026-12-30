//! Linux and Windows.

use std::env;
use std::path::{Path, PathBuf};
use std::process::Command;

use aratu_ui::ReplySender;

use crate::appointments::Appointment;
use crate::{Contact, calendar_file};

// The program that opens an address ends well also where no app takes it.
pub(crate) fn open_url(url: &str, sender: ReplySender<bool>) {
    let url = url.to_owned();
    std::thread::spawn(move || {
        let is_asked = ask_to_open(&url);
        sender.send(is_asked && can_open_url(&url));
    });
}

pub(crate) fn open_file(path: &Path, sender: ReplySender<bool>) {
    sender.send(path.exists() && ask_to_open(&path.to_string_lossy()));
}

fn ask_to_open(url: &str) -> bool {
    let mut command = if cfg!(windows) {
        let mut command = Command::new("rundll32");
        command.arg("url.dll,FileProtocolHandler");
        command
    } else {
        Command::new("xdg-open")
    };
    let asked = command.arg(url).spawn();
    if let Err(error) = &asked {
        eprintln!("cannot open {url}: {error}");
    }
    asked.is_ok()
}

pub(crate) fn can_open_url(url: &str) -> bool {
    let Some((scheme, _)) = url.split_once(':') else {
        return false;
    };
    let mut command = if cfg!(windows) {
        let mut command = Command::new("reg");
        let key = format!(r"HKEY_CLASSES_ROOT\{scheme}");
        command.args(["query", &key, "/v", "URL Protocol"]);
        command
    } else {
        let mut command = Command::new("xdg-mime");
        let kind = format!("x-scheme-handler/{scheme}");
        command.args(["query", "default", &kind]);
        command
    };
    let told = command.output();
    told.is_ok_and(|told| told.status.success() && !told.stdout.is_empty())
}

pub(crate) fn open_settings() {}

pub(crate) fn keep_awake(_is_on: bool) {}

pub(crate) fn share_text(_text: &str) {}

pub(crate) fn share_file(_path: &Path) {}

pub(crate) fn request_review() {}

pub(crate) fn copy(_text: &str) {}

pub(crate) fn copy_image(_path: &Path) {}

pub(crate) fn save_to_photos(_path: &Path, sender: ReplySender<bool>) {
    sender.send(false);
}

pub(crate) fn paste(sender: ReplySender<Option<String>>) {
    sender.send(None);
}

pub(crate) fn pick_photos(_limit: usize, sender: ReplySender<Vec<PathBuf>>) {
    sender.send(Vec::new());
}

pub(crate) fn pick_files(_: &[&str], _are_several: bool, sender: ReplySender<Vec<PathBuf>>) {
    sender.send(Vec::new());
}

pub(crate) fn pick_contacts(_are_several: bool, sender: ReplySender<Vec<Contact>>) {
    sender.send(Vec::new());
}

pub(crate) fn add_to_calendar(appointment: &Appointment, sender: ReplySender<bool>) {
    let file = calendar_file::write(appointment);
    sender.send(file.is_ok_and(|file| ask_to_open(&file.to_string_lossy())));
}

pub(crate) fn save_file(_path: &Path, sender: ReplySender<bool>) {
    sender.send(false);
}

#[expect(clippy::unnecessary_wraps, reason = "a phone may not give it back")]
pub(crate) fn read_secret(_key: &str) -> Result<Option<String>, String> {
    Ok(None)
}

pub(crate) fn write_secret(_key: &str, value: Option<&str>) -> Result<(), String> {
    match value {
        Some(_) => Err("this system has no key store for apps".into()),
        None => Ok(()),
    }
}

pub(crate) fn data_directory() -> PathBuf {
    if cfg!(windows) {
        directory("APPDATA", "AppData/Roaming")
    } else {
        directory("XDG_DATA_HOME", ".local/share")
    }
}

pub(crate) fn cache_directory() -> PathBuf {
    if cfg!(windows) {
        directory("LOCALAPPDATA", "AppData/Local")
    } else {
        directory("XDG_CACHE_HOME", ".cache")
    }
}

pub(crate) fn local_directory() -> PathBuf {
    if cfg!(windows) {
        directory("LOCALAPPDATA", "AppData/Local").with_extension("local")
    } else {
        directory("XDG_STATE_HOME", ".local/state")
    }
}

fn directory(variable: &str, in_home: &str) -> PathBuf {
    let chosen = env::var_os(variable).map(PathBuf::from);
    let directory = chosen.unwrap_or_else(|| env::home_dir().unwrap_or_default().join(in_home));
    let executable = env::current_exe().unwrap_or_default();
    directory.join(executable.file_stem().unwrap_or_default())
}
