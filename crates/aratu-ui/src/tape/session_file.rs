//! A session in a file of the app, for one that is shipped and whose user agrees.

use std::fs::File;
use std::io::{self, Write};
use std::panic;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::Duration;

use super::recorder::{Taping, end_tape, note_panic, record};

const LONGEST: usize = 32 << 20;
const MOST_OF_FILES: usize = 8 << 20;
const LONGEST_FAREWELL: Duration = Duration::from_secs(1);

enum Part {
    Told(Vec<u8>),
    AllIsWritten(Sender<()>),
}

/// Writes what is done in the app to a file, for `aratu replay` and `Replay::open`. Call it before `run`, and
/// only for a user who agrees: `aratu docs tests` says what is in the file, and what is not.
pub fn record_session(file: impl Into<PathBuf>) -> io::Result<()> {
    let file = File::create(file.into())?;
    let (parts, received) = channel();
    thread::Builder::new()
        .name("aratu-session".into())
        .spawn(move || write_to(file, &received))?;
    tell_of_panics(parts.clone());
    record(Taping {
        sink: Box::new(move |told| drop(parts.send(Part::Told(told.to_vec())))),
        has_digests: true,
        most_of_files: MOST_OF_FILES,
        longest: LONGEST,
    });
    Ok(())
}

/// Ends the file of `record_session` here, as before a screen with what nobody else may see. The app goes on.
pub fn end_session() {
    end_tape();
}

// On a thread of its own, as a call of the app cannot wait for the disk.
fn write_to(mut file: File, parts: &Receiver<Part>) {
    while let Ok(part) = parts.recv() {
        match part {
            Part::Told(told) => {
                if let Err(error) = file.write_all(&told) {
                    return eprintln!("the session cannot be written any further: {error}");
                }
            }
            Part::AllIsWritten(waiting) => drop(waiting.send(())),
        }
    }
}

// The process may end right after it.
fn tell_of_panics(parts: Sender<Part>) {
    let before = panic::take_hook();
    panic::set_hook(Box::new(move |told| {
        before(told);
        note_panic(&told.to_string());
        let (sender, is_written) = channel();
        let _ = parts.send(Part::AllIsWritten(sender));
        let _ = is_written.recv_timeout(LONGEST_FAREWELL);
    }));
}
