//! What an app tells `aratu run`. A thread of its own writes it, as no call of the app can wait for the
//! network.

use std::cell::RefCell;
use std::io;
use std::net::TcpStream;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread;
use std::time::Duration;

use aratu_dev::FromApp;

const LONGEST_FAREWELL: Duration = Duration::from_secs(2);

enum Letter {
    Message(FromApp),
    AllIsSent(Sender<()>),
}

thread_local! {
    static TOOL: RefCell<Option<Sender<Letter>>> = const { RefCell::new(None) };
}

pub(crate) fn write_to(stream: TcpStream) -> io::Result<()> {
    let (letters, received) = channel();
    thread::Builder::new()
        .name("aratu-tell".into())
        .spawn(move || write_all(stream, &received))?;
    TOOL.set(Some(letters));
    Ok(())
}

fn write_all(mut stream: TcpStream, letters: &Receiver<Letter>) {
    while let Ok(letter) = letters.recv() {
        match letter {
            Letter::Message(message) => {
                let _ = message.write_to(&mut stream);
            }
            Letter::AllIsSent(waiting) => drop(waiting.send(())),
        }
    }
}

fn send(letter: Letter) {
    TOOL.with_borrow(|tool| {
        if let Some(tool) = tool {
            let _ = tool.send(letter);
        }
    });
}

pub(crate) fn tell(message: FromApp) {
    send(Letter::Message(message));
}

pub(crate) fn wait_until_all_is_sent() {
    let (sender, all_is_sent) = channel();
    send(Letter::AllIsSent(sender));
    let _ = all_is_sent.recv_timeout(LONGEST_FAREWELL);
}
