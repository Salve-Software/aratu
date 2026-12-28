//! What a request sends: its text, and contents in between that are not copied into it.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::ops::Range;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::{Error, Result};

/// What a request takes for a file: its bytes, or its path. A file is read as it is sent, so one of any
/// length takes no memory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Content {
    Bytes(Arc<Vec<u8>>),
    File(PathBuf),
}

macro_rules! from_bytes {
    ($($kind:ty)*) => {
        $(impl From<$kind> for Content {
            fn from(bytes: $kind) -> Self {
                Self::Bytes(Arc::new(bytes.into()))
            }
        })*
    };
}

from_bytes!(Vec<u8> &[u8] &str String);

impl<const N: usize> From<[u8; N]> for Content {
    fn from(bytes: [u8; N]) -> Self {
        bytes.as_slice().into()
    }
}

impl<const N: usize> From<&[u8; N]> for Content {
    fn from(bytes: &[u8; N]) -> Self {
        bytes.as_slice().into()
    }
}

impl From<&Vec<u8>> for Content {
    fn from(bytes: &Vec<u8>) -> Self {
        bytes.as_slice().into()
    }
}

impl From<PathBuf> for Content {
    fn from(path: PathBuf) -> Self {
        Self::File(path)
    }
}

impl From<&PathBuf> for Content {
    fn from(path: &PathBuf) -> Self {
        Self::File(path.clone())
    }
}

impl From<&Path> for Content {
    fn from(path: &Path) -> Self {
        Self::File(path.into())
    }
}

/// A part of a body, for the platform that sends it.
#[derive(Clone, Debug)]
pub enum BodyPart {
    Bytes(Arc<Vec<u8>>, Range<usize>),
    File(PathBuf, u64),
}

impl BodyPart {
    fn length(&self) -> u64 {
        match self {
            Self::Bytes(_, range) => range.len() as u64,
            Self::File(_, length) => *length,
        }
    }
}

/// The body of a request in the order that it is sent, for a platform.
#[derive(Debug, Default)]
pub struct Body {
    parts: Vec<BodyPart>,
    open: Option<(usize, File)>,
}

fn unreadable(path: &Path, error: &io::Error) -> Error {
    Error::Other(format!("cannot read {}: {error}", path.display()))
}

impl Body {
    pub(crate) fn new(text: Vec<u8>, contents: Vec<(usize, Content)>) -> Result<Self> {
        if text.is_empty() && contents.is_empty() {
            return Ok(Self::default());
        }
        let text = Arc::new(text);
        let mut parts = Vec::with_capacity(2 * contents.len() + 1);
        let mut written = 0;
        for (at, content) in contents {
            parts.push(BodyPart::Bytes(Arc::clone(&text), written..at));
            written = at;
            parts.push(match content {
                Content::Bytes(bytes) => {
                    let whole = 0..bytes.len();
                    BodyPart::Bytes(bytes, whole)
                }
                Content::File(path) => {
                    let length = File::open(&path).and_then(|file| file.metadata());
                    let length = length.map_err(|error| unreadable(&path, &error))?.len();
                    BodyPart::File(path, length)
                }
            });
        }
        let end = text.len();
        parts.push(BodyPart::Bytes(text, written..end));
        parts.retain(|part| part.length() > 0);
        Ok(Self { parts, open: None })
    }

    pub fn parts(&self) -> &[BodyPart] {
        &self.parts
    }

    pub fn into_parts(self) -> Vec<BodyPart> {
        self.parts
    }

    pub fn length(&self) -> u64 {
        self.parts.iter().map(BodyPart::length).sum()
    }

    /// Copies the bytes from an offset on, and returns how many: fewer than there is room for at the end
    /// of a part, and none only at the end of the body.
    pub fn read_at(&mut self, offset: u64, into: &mut [u8]) -> Result<usize> {
        let mut start = 0;
        if into.is_empty() {
            return Ok(0);
        }
        for (index, part) in self.parts.iter().enumerate() {
            let inside = offset - start;
            let left = part.length().saturating_sub(inside);
            if left == 0 {
                start += part.length();
                continue;
            }
            let count = into.len().min(usize::try_from(left).unwrap_or(usize::MAX));
            match part {
                BodyPart::Bytes(bytes, range) => {
                    let from = range.start + inside as usize;
                    into[..count].copy_from_slice(&bytes[from..from + count]);
                    return Ok(count);
                }
                BodyPart::File(path, _) => {
                    let open = &mut self.open;
                    let read = read_file(open, (index, path), inside, &mut into[..count]);
                    return read.map_err(|error| unreadable(path, &error));
                }
            }
        }
        Ok(0)
    }

    pub(crate) fn read_whole(&mut self) -> Result<Vec<u8>> {
        let mut whole = vec![0; self.length() as usize];
        let mut read = 0;
        while read < whole.len() {
            read += self.read_at(read as u64, &mut whole[read..])?;
        }
        Ok(whole)
    }
}

fn read_file(
    open: &mut Option<(usize, File)>,
    (index, path): (usize, &Path),
    offset: u64,
    into: &mut [u8],
) -> io::Result<usize> {
    let opened = open.take().filter(|(of, _)| *of == index);
    let mut file = match opened {
        Some((_, file)) => file,
        None => File::open(path)?,
    };
    file.seek(SeekFrom::Start(offset))?;
    let count = file.read(into)?;
    *open = Some((index, file));
    if count == 0 {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            "it became shorter while it was sent",
        ));
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::{Method, Request};

    fn file(name: &str, content: &[u8]) -> PathBuf {
        let path = std::env::temp_dir().join(format!("aratu-{name}-{}", std::process::id()));
        fs::write(&path, content).expect("a file");
        path
    }

    #[test]
    fn a_body_is_read_from_any_place_as_if_it_were_whole() {
        let photo: Vec<u8> = (0..=255).cycle().take(1_000).collect();
        let path = file("photo", &photo);
        let form = Request::post("https://tide.example", "")
            .part("name", "Tide")
            .file("photo", "boat.jpg", &path)
            .file("again", "boat.jpg", &photo)
            .file("empty", "empty.txt", "");
        let whole = form.clone().with_whole_body().expect("the file").body;
        let found = |part: &[u8]| whole.windows(part.len()).filter(|it| *it == part).count();
        assert_eq!((found(&photo), found(b"Tide")), (2, 1));

        let mut body = form.clone().take_body().expect("the file");
        assert_eq!(body.length(), whole.len() as u64);
        for room in [1, 7, 300, 5_000] {
            let mut read = Vec::new();
            loop {
                let mut part = vec![0; room];
                let count = body.read_at(read.len() as u64, &mut part);
                match count.expect("the file") {
                    0 => break,
                    count => read.extend_from_slice(&part[..count]),
                }
            }
            assert_eq!(read, whole, "{room} bytes at a time");
        }
        fs::remove_file(path).expect("the file");
    }

    #[test]
    fn a_file_can_be_the_whole_body() {
        let path = file("whole", b"low at six");
        let request = Request::new(Method::Put, "https://tide.example").body(&path);
        assert_eq!(request.body, b"", "it is not read before it is sent");
        let sent = request.clone().with_whole_body().expect("the file");
        assert_eq!(sent.body, b"low at six");
        assert_eq!(request.body("other").body, b"other");
        fs::remove_file(path).expect("the file");
    }

    #[test]
    fn a_file_that_cannot_be_read_is_told_by_its_name() {
        let missing = Request::post("https://tide.example", Path::new("/nowhere/boat.jpg"));
        let error = missing.with_whole_body().expect_err("nothing is there");
        assert!(error.to_string().contains("cannot read /nowhere/boat.jpg"));

        let path = file("shorter", &[7; 100]);
        let mut body = Request::post("", &path).take_body().expect("the file");
        fs::write(&path, [7; 10]).expect("a file");
        let mut room = [0; 100];
        assert_eq!(body.read_at(0, &mut room), Ok(10));
        assert!(body.read_at(10, &mut room).is_err());
        fs::remove_file(path).expect("the file");
    }

    #[test]
    fn a_request_that_is_sent_again_has_its_bytes_once() {
        let mut request = Request::post("https://tide.example", vec![7; 100]);
        request.share_body();
        let copies = [request.clone(), request.clone()];
        let addresses = copies.map(|mut copy| {
            let parts = copy.take_body().expect("bytes").into_parts();
            let [BodyPart::Bytes(bytes, range)] = &parts[..] else {
                panic!("one part: {parts:?}");
            };
            assert_eq!(*range, 0..100);
            bytes.as_ptr()
        });
        assert_eq!(addresses[0], addresses[1]);
    }
}
