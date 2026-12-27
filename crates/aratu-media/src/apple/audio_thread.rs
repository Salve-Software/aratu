//! A thread for all that waits for the system's server of sound, which takes some milliseconds to answer.

use std::sync::OnceLock;
use std::sync::mpsc::{Sender, channel};
use std::thread;

use objc2::rc::autoreleasepool;

type Work = Box<dyn FnOnce() + Send>;

pub(super) fn on_audio_thread(work: impl FnOnce() + Send + 'static) {
    static THREAD: OnceLock<Sender<Work>> = OnceLock::new();
    let thread = THREAD.get_or_init(|| {
        let (sender, work) = channel::<Work>();
        let thread = thread::Builder::new().name("aratu-audio".into());
        let begun = thread.spawn(move || {
            for work in work {
                autoreleasepool(|_| work());
            }
        });
        begun.expect("a thread for sound");
        sender
    });
    let _is_heard = thread.send(Box::new(work));
}
