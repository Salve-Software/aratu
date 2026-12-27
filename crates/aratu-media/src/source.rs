//! What there is to play, and the file that a system reads it from.

use std::fmt;
use std::fs;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

/// What a player or a sound plays: an address, a file, or bytes that are in the app. A text with `://`
/// in it is an address, and another one the path of a file.
#[derive(Clone, PartialEq, Eq)]
pub enum MediaSource {
    Url(Arc<str>),
    File(PathBuf),
    Static(&'static [u8]),
    Bytes(Arc<[u8]>),
}

// A test that fails would print each byte of a film.
impl fmt::Debug for MediaSource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Url(url) => write!(f, "Url({url:?})"),
            Self::File(path) => write!(f, "File({path:?})"),
            Self::Static(bytes) => write!(f, "Static({} bytes)", bytes.len()),
            Self::Bytes(bytes) => write!(f, "Bytes({} bytes)", bytes.len()),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Place {
    Address(Arc<str>),
    File(PathBuf),
}

impl From<&str> for MediaSource {
    fn from(text: &str) -> Self {
        if text.contains("://") {
            Self::Url(text.into())
        } else {
            Self::File(text.into())
        }
    }
}

impl From<String> for MediaSource {
    fn from(text: String) -> Self {
        text.as_str().into()
    }
}

impl From<&String> for MediaSource {
    fn from(text: &String) -> Self {
        text.as_str().into()
    }
}

impl From<PathBuf> for MediaSource {
    fn from(path: PathBuf) -> Self {
        Self::File(path)
    }
}

impl From<&Path> for MediaSource {
    fn from(path: &Path) -> Self {
        Self::File(path.to_owned())
    }
}

impl From<&'static [u8]> for MediaSource {
    fn from(bytes: &'static [u8]) -> Self {
        Self::Static(bytes)
    }
}

impl<const N: usize> From<&'static [u8; N]> for MediaSource {
    fn from(bytes: &'static [u8; N]) -> Self {
        Self::Static(bytes)
    }
}

impl From<Arc<[u8]>> for MediaSource {
    fn from(bytes: Arc<[u8]>) -> Self {
        Self::Bytes(bytes)
    }
}

impl From<Vec<u8>> for MediaSource {
    fn from(bytes: Vec<u8>) -> Self {
        Self::Bytes(bytes.into())
    }
}

// The players of the systems read files, and that of Apple tells what is in one by the end of its name.
pub fn write_once(bytes: &[u8], folder: &Path) -> io::Result<PathBuf> {
    let mut hasher = DefaultHasher::new();
    bytes.hash(&mut hasher);
    let name = format!("{:016x}.{}", hasher.finish(), extension_of(bytes));
    let path = folder.join(name);
    let length = fs::metadata(&path).map(|file| file.len());
    if length.is_ok_and(|length| length == bytes.len() as u64) {
        return Ok(path);
    }
    fs::create_dir_all(folder)?;
    let unfinished = path.with_extension("part");
    fs::write(&unfinished, bytes)?;
    fs::rename(&unfinished, &path)?;
    Ok(path)
}

pub(crate) fn extension_of(bytes: &[u8]) -> &'static str {
    let at = |from: usize, mark: &[u8]| bytes.get(from..from + mark.len()) == Some(mark);
    if at(4, b"ftyp") {
        return if at(8, b"M4A") || at(8, b"M4B") {
            "m4a"
        } else if at(8, b"qt") {
            "mov"
        } else {
            "mp4"
        };
    }
    let marks: [(&[u8], &str); 8] = [
        (b"RIFF", "wav"),
        (b"ID3", "mp3"),
        (b"fLaC", "flac"),
        (b"OggS", "ogg"),
        (b"caff", "caf"),
        (b"FORM", "aiff"),
        (b"\x1a\x45\xdf\xa3", "webm"),
        (b"#EXTM3U", "m3u8"),
    ];
    let known = marks.into_iter().find(|(mark, _)| at(0, mark));
    known.map_or_else(|| extension_of_frames(bytes), |(_, extension)| extension)
}

fn extension_of_frames(bytes: &[u8]) -> &'static str {
    match bytes {
        [0xff, second, ..] if second & 0xf6 == 0xf0 => "aac",
        [0xff, second, ..] if second & 0xe0 == 0xe0 => "mp3",
        _ => "bin",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_an_address_or_a_path() {
        let source = |text: &str| MediaSource::from(text);
        let address = "https://tides.example/low.mp3";
        assert_eq!(source(address), MediaSource::Url(address.into()));
        let path = "/data/user/0/tides/low.mp3";
        assert_eq!(source(path), MediaSource::File(path.into()));
        assert_eq!(MediaSource::from(path.to_owned()), source(path));
    }

    #[test]
    fn a_failed_test_does_not_print_the_bytes() {
        let source = MediaSource::from(vec![7; 1_000]);
        assert_eq!(format!("{source:?}"), "Bytes(1000 bytes)");
    }

    #[test]
    fn a_file_is_known_by_its_first_bytes() {
        let cases: [(&[u8], &str); 12] = [
            (b"\0\0\0\x20ftypisom", "mp4"),
            (b"\0\0\0\x20ftypM4A ", "m4a"),
            (b"\0\0\0\x14ftypqt  ", "mov"),
            (b"RIFF\x24\x08\0\0WAVE", "wav"),
            (b"ID3\x04\0", "mp3"),
            (b"\xff\xfb\x90\x44", "mp3"),
            (b"\xff\xf1\x50\x80", "aac"),
            (b"fLaC\0\0\0\x22", "flac"),
            (b"OggS\0\x02", "ogg"),
            (b"caff\0\x01", "caf"),
            (b"tide", "bin"),
            (b"", "bin"),
        ];
        for (bytes, extension) in cases {
            assert_eq!(extension_of(bytes), extension, "{bytes:?}");
        }
    }

    #[test]
    fn bytes_are_written_once() {
        let folder = std::env::temp_dir().join(format!("aratu-media-{}", std::process::id()));
        let [bell, gong] = [b"RIFF bell", b"RIFF gong"];
        let path = write_once(bell, &folder).expect("a file");
        assert_eq!(fs::read(&path).expect("the file"), bell);
        assert_eq!(path.extension().and_then(|it| it.to_str()), Some("wav"));
        let written = |path: &Path| fs::metadata(path).and_then(|file| file.modified()).ok();
        let first = written(&path);
        assert_eq!(write_once(bell, &folder).expect("the same file"), path);
        assert_eq!(written(&path), first);
        assert_ne!(write_once(gong, &folder).expect("another"), path);
        fs::write(&path, "RI").expect("a file that was cut");
        write_once(bell, &folder).expect("a file");
        assert_eq!(fs::read(&path).expect("the file"), bell);
        fs::remove_dir_all(folder).expect("the files of this test");
    }
}
