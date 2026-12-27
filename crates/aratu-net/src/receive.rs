use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

use crate::{Error, Response, Result};

const LARGEST_RESERVE: usize = 64 << 20;

/// Receives a response as it arrives, on any thread. It is dropped when the request is cancelled.
pub trait Receive: Send {
    /// Hears how many bytes of the body were sent, of how many: all of them before `head`. A redirect
    /// may send them again. Without a body nothing is told.
    fn sent(&mut self, sent: u64, whole: u64) {
        let _ = (sent, whole);
    }

    /// Receives the response with an empty body.
    fn head(&mut self, response: Response);

    /// Receives the next bytes of the body, decompressed.
    fn data(&mut self, bytes: &[u8]);

    /// Returns how many more bytes it takes. The request asks after each `data`, and pauses at zero
    /// until `RequestHandle::resume`. More may come where the system reads in large parts.
    fn room(&self) -> usize;

    /// Ends the response. An error can come at any point, even before the head.
    fn end(self: Box<Self>, result: Result<()>);
}

/// Receives the result, on any thread.
pub type Callback = Box<dyn FnOnce(Result<Response>) + Send>;

struct Collector {
    response: Response,
    callback: Callback,
}

/// Collects a whole response for a callback.
pub fn collect(callback: Callback) -> Box<dyn Receive> {
    Box::new(Collector {
        response: Response::default(),
        callback,
    })
}

impl Receive for Collector {
    fn head(&mut self, response: Response) {
        let length = response.header("Content-Length");
        let length = length.and_then(|text| text.parse().ok()).unwrap_or(0);
        self.response = response;
        self.response.body.reserve(length.min(LARGEST_RESERVE));
    }

    fn data(&mut self, bytes: &[u8]) {
        self.response.body.extend_from_slice(bytes);
    }

    fn room(&self) -> usize {
        usize::MAX
    }

    fn end(self: Box<Self>, result: Result<()>) {
        let Self { response, callback } = *self;
        callback(result.map(|()| response));
    }
}

struct PartialFile {
    path: PathBuf,
    file: io::Result<File>,
}

impl PartialFile {
    fn beside(target: &Path) -> Self {
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let mut path = target.as_os_str().to_owned();
        path.push(format!(".{}.part", NEXT.fetch_add(1, Ordering::Relaxed)));
        let path = PathBuf::from(path);
        let file = File::create(&path);
        Self { path, file }
    }

    fn write(&mut self, bytes: &[u8]) {
        if let Ok(file) = &mut self.file
            && let Err(error) = file.write_all(bytes)
        {
            self.file = Err(error);
        }
    }

    fn move_to(mut self, target: &Path) -> io::Result<()> {
        std::mem::replace(&mut self.file, Err(io::ErrorKind::Other.into()))?;
        fs::rename(&self.path, target)
    }
}

impl Drop for PartialFile {
    fn drop(&mut self) {
        let _it_may_have_moved = fs::remove_file(&self.path);
    }
}

struct Download {
    target: PathBuf,
    file: Option<PartialFile>,
    refusal: Collector,
}

/// Writes the body of a successful response to a file, which appears once it is complete. The
/// callback receives the response without that body.
pub fn save(target: PathBuf, callback: Callback) -> Box<dyn Receive> {
    let response = Response::default();
    Box::new(Download {
        target,
        file: None,
        refusal: Collector { response, callback },
    })
}

impl Receive for Download {
    fn head(&mut self, response: Response) {
        let is_ok = response.is_ok();
        self.refusal.response = response;
        self.file = is_ok.then(|| PartialFile::beside(&self.target));
    }

    fn data(&mut self, bytes: &[u8]) {
        match &mut self.file {
            Some(file) => file.write(bytes),
            None => self.refusal.data(bytes),
        }
    }

    fn room(&self) -> usize {
        usize::MAX
    }

    fn end(self: Box<Self>, result: Result<()>) {
        let Self {
            target,
            file,
            refusal,
        } = *self;
        let result = result.and_then(|()| {
            let moved = file.map_or(Ok(()), |file| file.move_to(&target));
            moved.map_err(|error| Error::Other(format!("{}: {error}", target.display())))
        });
        Box::new(refusal).end(result);
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Receiver, channel};

    use super::*;

    fn callback() -> (Callback, Receiver<Result<Response>>) {
        let (sender, results) = channel();
        let callback = move |result| sender.send(result).expect("a receiver");
        (Box::new(callback), results)
    }

    fn head(status: u16) -> Response {
        Response {
            status,
            ..Response::default()
        }
    }

    fn directory(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("aratu-net-{name}-{}", std::process::id()));
        fs::create_dir_all(&path).expect("a directory");
        path
    }

    fn files(directory: &Path) -> Vec<String> {
        let entries = fs::read_dir(directory).expect("a directory").flatten();
        let names = entries.map(|entry| entry.file_name().to_string_lossy().into_owned());
        names.collect()
    }

    #[test]
    fn the_parts_of_a_body_are_joined() {
        let (callback, results) = callback();
        let mut receiver = collect(callback);
        receiver.head(Response {
            headers: vec![("content-length".into(), "7".into())],
            ..head(200)
        });
        receiver.data(b"low ");
        receiver.data(b"six");
        receiver.end(Ok(()));
        let response = results.recv().expect("a result").expect("a response");
        assert_eq!((response.status, &*response.body), (200, &b"low six"[..]));
    }

    #[test]
    fn a_saved_body_appears_in_its_file_once_it_is_complete() {
        let directory = directory("saved");
        let target = directory.join("tides.txt");
        let (callback, results) = callback();
        let mut receiver = save(target.clone(), callback);
        receiver.head(head(200));
        receiver.data(b"low ");
        assert!(!target.exists());
        receiver.data(b"six");
        receiver.end(Ok(()));

        let response = results.recv().expect("a result").expect("a response");
        assert!(response.is_ok() && response.body.is_empty());
        assert_eq!(fs::read(&target).expect("the file"), b"low six");
        assert_eq!(files(&directory), ["tides.txt"]);
        fs::remove_dir_all(directory).expect("the directory");
    }

    #[test]
    fn a_download_that_fails_or_is_cancelled_leaves_no_file() {
        let directory = directory("failed");
        let target = directory.join("tides.txt");
        for is_cancelled in [false, true] {
            let (callback, results) = callback();
            let mut receiver = save(target.clone(), callback);
            receiver.head(head(200));
            receiver.data(b"low ");
            if is_cancelled {
                drop(receiver);
            } else {
                receiver.end(Err(Error::TimedOut));
                assert_eq!(results.recv(), Ok(Err(Error::TimedOut)));
            }
            assert_eq!(files(&directory), [""; 0]);
        }
        fs::remove_dir_all(directory).expect("the directory");
    }

    #[test]
    fn the_body_of_an_error_status_is_not_saved() {
        let directory = directory("refused");
        let (callback, results) = callback();
        let mut receiver = save(directory.join("tides.txt"), callback);
        receiver.head(head(404));
        receiver.data(b"nothing here");
        receiver.end(Ok(()));
        let response = results.recv().expect("a result").expect("a response");
        assert_eq!(
            (response.status, &*response.body),
            (404, &b"nothing here"[..])
        );
        assert_eq!(files(&directory), [""; 0]);
        fs::remove_dir_all(directory).expect("the directory");
    }

    #[test]
    fn a_file_that_cannot_be_written_is_an_error() {
        let (callback, results) = callback();
        let mut receiver = save("/nowhere/at/all/tides.txt".into(), callback);
        receiver.head(head(200));
        receiver.data(b"low six");
        receiver.end(Ok(()));
        let result = results.recv().expect("a result");
        assert!(matches!(result, Err(Error::Other(_))), "{result:?}");
    }
}
