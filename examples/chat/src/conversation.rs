//! The messages, and the other person, who answers after a while.

use std::time::Duration;

use aratu::{Signal, after, signal};

const PAGE: usize = 40;
const READING_TIME: Duration = Duration::from_millis(700);
const TYPING_TIME: Duration = Duration::from_millis(1_400);

const PHRASES: [&str; 12] = [
    "Are you up?",
    "The boat leaves at seven, so be at the pier a little before that.",
    "Ok!",
    "I looked at the tide table. Low at 6:40, which gives us two hours on the sandbank before the \
     water comes back.",
    "Can you bring the big thermos? Mine leaks.",
    "Sure",
    "There were crabs all over the rocks yesterday, hundreds of them, and every one of them walked \
     away sideways as soon as I took the camera out.",
    "Ha",
    "I have the hats, the water and something to eat.",
    "Did you ask your sister?",
    "She comes later, with the kids, on the ten o'clock boat.",
    "See you there",
];

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Message {
    pub(crate) id: u64,
    pub(crate) is_mine: bool,
    pub(crate) words: String,
}

fn message_of_long_ago(id: u64) -> Message {
    let mixed = id.wrapping_mul(2_654_435_761) >> 7;
    let at = usize::try_from(mixed % PHRASES.len() as u64).unwrap_or(0);
    Message {
        id,
        is_mine: mixed % 5 < 2,
        words: PHRASES[at].to_owned(),
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Conversation {
    pub(crate) messages: Signal<Vec<Message>>,
    pub(crate) is_answering: Signal<bool>,
    newest: Signal<u64>,
}

impl Conversation {
    pub(crate) fn new(count: u64) -> Self {
        let oldest = (count + 1).saturating_sub(PAGE as u64).max(1);
        Self {
            messages: signal((oldest..=count).map(message_of_long_ago).collect()),
            is_answering: signal(false),
            newest: signal(count),
        }
    }

    pub(crate) fn load_older(self) {
        let first = self
            .messages
            .with(|messages| messages.first().map(|first| first.id));
        let Some(first) = first.filter(|first| *first > 1) else {
            return;
        };
        let from = first.saturating_sub(PAGE as u64).max(1);
        self.messages.update(|messages| {
            messages.splice(0..0, (from..first).map(message_of_long_ago));
        });
    }

    fn add(self, is_mine: bool, words: &str) {
        self.newest.update(|newest| *newest += 1);
        let id = self.newest.get_untracked();
        let words = words.to_owned();
        let message = Message { id, is_mine, words };
        self.messages.update(|messages| messages.push(message));
    }

    pub(crate) fn send(self, words: &str) {
        self.add(true, words);
        after(READING_TIME, move || self.is_answering.set(true));
        after(READING_TIME + TYPING_TIME, move || self.answer());
    }

    fn answer(self) {
        let at = self.newest.get_untracked() as usize % PHRASES.len();
        self.is_answering.set(false);
        self.add(false, PHRASES[at]);
    }

    pub(crate) fn delete(self, id: u64) {
        self.messages
            .update(|messages| messages.retain(|message| message.id != id));
    }
}
