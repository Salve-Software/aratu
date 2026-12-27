//! How much of a request was sent, told to a signal.

use std::future::{Future, poll_fn};
use std::pin::pin;
use std::task::{Context, Poll};

use aratu_net::{Receive, Response, Result};
use aratu_reactive::Signal;

use super::mailbox::Mailbox;

type Part = Mailbox<Option<f32>>;

struct Reporter {
    receiver: Box<dyn Receive>,
    part: Part,
}

impl Receive for Reporter {
    fn sent(&mut self, sent: u64, whole: u64) {
        let part = sent as f32 / whole.max(1) as f32;
        self.part.update(|told| *told = Some(part));
    }

    fn head(&mut self, response: Response) {
        self.receiver.head(response);
    }

    fn data(&mut self, bytes: &[u8]) {
        self.receiver.data(bytes);
    }

    fn room(&self) -> usize {
        self.receiver.room()
    }

    fn end(self: Box<Self>, result: Result<()>) {
        self.receiver.end(result);
    }
}

trait Report {
    fn around(&self, receiver: Box<dyn Receive>) -> Box<dyn Receive>;

    fn begin(&self);

    fn tell(&self, cx: &mut Context<'_>);
}

struct ToSignal {
    signal: Signal<f32>,
    part: Part,
}

impl Report for ToSignal {
    fn around(&self, receiver: Box<dyn Receive>) -> Box<dyn Receive> {
        let part = self.part.clone();
        Box::new(Reporter { receiver, part })
    }

    fn begin(&self) {
        self.signal.set(0.0);
    }

    fn tell(&self, cx: &mut Context<'_>) {
        while let Poll::Ready(part) = self.part.poll_for(cx, Option::take) {
            self.signal.set(part);
        }
    }
}

#[derive(Default)]
pub(super) struct Upload(Option<Box<dyn Report>>);

impl Upload {
    pub(super) fn told_to(signal: Signal<f32>) -> Self {
        let part = Mailbox::new(None);
        Self(Some(Box::new(ToSignal { signal, part })))
    }

    pub(super) fn around(&self, receiver: Box<dyn Receive>) -> Box<dyn Receive> {
        match &self.0 {
            Some(report) => report.around(receiver),
            None => receiver,
        }
    }

    pub(super) async fn follow<T>(&self, answer: impl Future<Output = T>) -> T {
        if let Some(report) = &self.0 {
            report.begin();
        }
        let mut answer = pin!(answer);
        poll_fn(|cx| {
            if let Some(report) = &self.0 {
                report.tell(cx);
            }
            answer.as_mut().poll(cx)
        })
        .await
    }
}
