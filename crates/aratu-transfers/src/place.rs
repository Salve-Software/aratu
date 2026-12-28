//! Where a file of the app is. Each version of an app has its folders at another address on an iPhone, so
//! what is kept is the way from them.

use std::path::{Path, PathBuf};
use std::{fmt, fs};

use aratu_system::{cache_directory, data_directory, local_directory};
use aratu_ui::{fact, is_taped, note_files};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Place {
    Data(PathBuf),
    Cache(PathBuf),
    Local(PathBuf),
    Elsewhere(PathBuf),
}

impl Place {
    pub(crate) fn of(file: &Path) -> Self {
        let inside = |folder: &Path| file.strip_prefix(folder).ok().map(Path::to_owned);
        if let Some(own) = inside(&data_directory()) {
            Self::Data(own)
        } else if let Some(own) = inside(&cache_directory()) {
            Self::Cache(own)
        } else if let Some(own) = inside(&local_directory()) {
            Self::Local(own)
        } else {
            Self::Elsewhere(file.to_owned())
        }
    }

    pub(crate) fn path(&self) -> PathBuf {
        match self {
            Self::Data(own) => data_directory().join(own),
            Self::Cache(own) => cache_directory().join(own),
            Self::Local(own) => local_directory().join(own),
            Self::Elsewhere(file) => file.clone(),
        }
    }

    // A session may have no room for the file, and knows how long it is.
    pub(crate) fn length(&self) -> Option<u64> {
        let length = || {
            let about = fs::metadata(self.path()).ok()?;
            about.is_file().then_some(about.len())
        };
        fact(|| format!("length of {self}"), length)
    }

    pub(crate) fn note(&self) {
        let (kind, folder) = match self {
            Self::Data(_) => ("data", data_directory()),
            Self::Cache(_) => ("cache", cache_directory()),
            Self::Local(_) => ("local", local_directory()),
            Self::Elsewhere(_) => return,
        };
        if is_taped() {
            note_files(kind, &folder, &[self.path()]);
        }
    }
}

impl fmt::Display for Place {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Data(own) => write!(out, "data/{}", own.display()),
            Self::Cache(own) => write!(out, "cache/{}", own.display()),
            Self::Local(own) => write!(out, "local/{}", own.display()),
            Self::Elsewhere(file) => write!(out, "{}", file.display()),
        }
    }
}
