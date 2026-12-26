//! A thread that draws what is not on the screen yet. The system may take longer than a frame to make
//! a buffer, or to take back one that was drawn in.

use std::io;
use std::sync::mpsc::{Receiver, SendError, Sender, TryRecvError, channel};
use std::thread;
use std::time::{Duration, Instant};

use aratu_android::{ForeignLooper, SharedBuffer, ThreadRole};
use aratu_surfaces::Errand;

use super::compositor::Pixels;
use crate::trace::in_span;

const STACK_BYTES: usize = 256 << 10;

type Done = io::Result<(Errand<SharedBuffer>, Duration)>;

pub(super) struct Helper {
    looper: ForeignLooper,
    thread: Option<(Sender<Errand<SharedBuffer>>, Receiver<Done>)>,
    done_here: Option<Done>,
    drawing: Duration,
}

fn do_errand(mut errand: Errand<SharedBuffer>) -> Done {
    let buffer = errand.buffer().take();
    let mut buffer = buffer.map_or_else(|| SharedBuffer::allocate(errand.size()), Ok)?;
    let mut drawing = Duration::ZERO;
    if errand.has_drawing() {
        let began = Instant::now();
        errand.draw(&mut Pixels(buffer.lock()?));
        drawing = began.elapsed();
    }
    *errand.buffer() = Some(buffer);
    Ok((errand, drawing))
}

impl Helper {
    pub(super) fn new(looper: ForeignLooper) -> Self {
        Self {
            looper,
            thread: None,
            done_here: None,
            drawing: Duration::ZERO,
        }
    }

    pub(super) fn send(&mut self, errand: Errand<SharedBuffer>) {
        let looper = &self.looper;
        let (errands, _) = self.thread.get_or_insert_with(|| {
            let ((errands, asked), (finish, done)) = (channel(), channel());
            let looper = looper.clone();
            let help = move || {
                ThreadRole::DrawsAhead.take();
                for errand in asked {
                    if finish
                        .send(in_span(c"ahead", || do_errand(errand)))
                        .is_err()
                    {
                        return;
                    }
                    looper.wake();
                }
            };
            let thread = thread::Builder::new().name("aratu-ahead".into());
            let _is_started = thread.stack_size(STACK_BYTES).spawn(help);
            (errands, done)
        });
        if let Err(SendError(errand)) = errands.send(errand) {
            self.thread = None;
            self.done_here = Some(do_errand(errand));
        }
    }

    pub(super) fn receive(&mut self, is_awaited: bool) -> io::Result<Option<Errand<SharedBuffer>>> {
        if let Some(done) = self.done_here.take() {
            return self.count(done);
        }
        let received = match &self.thread {
            Some((_, done)) if is_awaited => in_span(c"await", || done.recv().ok()),
            Some((_, done)) => match done.try_recv() {
                Err(TryRecvError::Empty) => return Ok(None),
                received => received.ok(),
            },
            None => None,
        };
        let Some(done) = received else {
            self.thread = None;
            return Err(io::ErrorKind::BrokenPipe.into());
        };
        self.count(done)
    }

    fn count(&mut self, done: Done) -> io::Result<Option<Errand<SharedBuffer>>> {
        let (errand, drawing) = done?;
        self.drawing += drawing;
        Ok(Some(errand))
    }

    pub(super) fn take_drawing_time(&mut self) -> Duration {
        std::mem::take(&mut self.drawing)
    }

    pub(super) fn go_home(&mut self) {
        self.thread = None;
    }
}
