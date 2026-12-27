//! A conversation with a server and a socket. The newest message is in sight, and one that comes
//! moves nothing for who reads further up. What is sent is there at once, and says if it was not
//! heard.

use std::collections::BTreeMap;
use std::time::Duration;

use aratu::net::{Request, Result, WebSocket};
use aratu::prelude::*;
use aratu::system::copy;
use serde::{Deserialize, Serialize};

const MESSAGES: &str = "https://boat.example/messages";
const LIVE: &str = "wss://boat.example/live";
const ME: &str = "Bea";
const PAUSE: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
enum State {
    #[default]
    Heard,
    OnItsWay,
    Failed,
}

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Message {
    id: String,
    from: String,
    text: String,
    at: Moment,
    #[serde(default)]
    state: State,
}

#[derive(Clone, Copy)]
struct Chat {
    messages: Signal<Vec<Message>>,
    is_offline: Signal<bool>,
    position: Signal<f64>,
}

async fn load() -> Result<Vec<Message>> {
    fetch(MESSAGES).await?.ok()?.json()
}

// The phone gives the id, so that the server knows a message that it hears twice.
async fn post(id: &str, text: &str) -> Result<()> {
    let message = BTreeMap::from([("id", id), ("text", text)]);
    let request = Request::post(MESSAGES, "").json(&message)?;
    fetch(request).await?.ok()?;
    Ok(())
}

impl Chat {
    fn open() -> Self {
        let chat = Self {
            messages: persisted("messages", Vec::new()),
            is_offline: signal(false),
            position: signal(0.0),
        };
        chat.messages.update(|messages| {
            let was_on_its_way = |message: &&mut Message| message.state == State::OnItsWay;
            let lost = messages.iter_mut().filter(was_on_its_way);
            lost.for_each(|message| message.state = State::Failed);
        });
        spawn(chat.listen());
        chat
    }

    // It asks for the messages once the socket is there, so that none is lost in between.
    async fn listen(self) {
        loop {
            let socket = WebSocket::connect(LIVE).await;
            let known = load().await;
            self.is_offline.set(known.is_err());
            self.take_in(known.unwrap_or_default());
            if let Ok(socket) = socket {
                while let Ok(Some(message)) = socket.receive().await {
                    self.take_in(message.parse());
                }
            }
            sleep(PAUSE).await;
        }
    }

    fn take_in(self, heard: impl IntoIterator<Item = Message>) {
        self.messages.update(|messages| {
            for message in heard {
                messages.retain(|known| known.id != message.id);
                messages.push(message);
            }
            messages.sort_by_key(|message| message.at);
        });
    }

    fn send(self, text: String) {
        let at = Moment::now();
        let id = format!("{ME} {}", at.unix_millis());
        self.take_in([Message {
            id: id.clone(),
            from: ME.to_owned(),
            text: text.clone(),
            at,
            state: State::OnItsWay,
        }]);
        self.deliver(id, text);
        scroll_to(self.position, f64::MAX);
    }

    fn deliver(self, id: String, text: String) {
        self.set_state(&id, State::OnItsWay);
        spawn(async move {
            let state = match post(&id, &text).await {
                Ok(()) => State::Heard,
                Err(_) => State::Failed,
            };
            self.set_state(&id, state);
        });
    }

    fn set_state(self, id: &str, state: State) {
        self.messages.update(|messages| {
            if let Some(message) = messages.iter_mut().find(|message| message.id == id) {
                message.state = state;
            }
        });
    }
}

pub(crate) fn sample() -> Element {
    let chat = Chat::open();
    let is_at_end = signal(true);
    let rows = list_of(
        chat.messages,
        |message| message.id.clone(),
        move |message| bubble(chat, message),
    )
    .stick_to_end()
    .near_end(40.0, is_at_end)
    .position(chat.position)
    .keyboard_dismiss(KeyboardDismiss::Interactive);

    let count = move || chat.messages.with(Vec::len);
    let seen = signal(0);
    effect(move || {
        if is_at_end.get() {
            seen.set(count());
        }
    });
    let new = move || count().saturating_sub(seen.get());
    let to_new = move || {
        let words = button(move || format!("{} new", new()));
        let go = move || scroll_to(chat.position, f64::MAX);
        words.icon(icons::DOWN).small().on_tap(go).into()
    };
    let over_the_end = row()
        .absolute()
        .left(0.0)
        .right(0.0)
        .bottom(8.0)
        .justify(Justify::Center)
        .hit_test(HitTest::Listeners)
        .child(show(move || new() > 0, to_new));

    let offline = || caption("No network, so this may be old").padding(12.0);
    let content = column()
        .child(show(chat.is_offline, offline))
        .child(column().flex(1.0).child(rows.flex(1.0)).child(over_the_end));
    page("Boat").filled_by(content).footer(writing(chat)).into()
}

fn bubble(chat: Chat, message: Signal<Message>) -> Element {
    let is_mine = message.with_untracked(|message| message.from == ME);
    let side = if is_mine { Align::End } else { Align::Start };
    let paper = if is_mine { theme::accent } else { theme::field };
    let ink = if is_mine {
        theme::on_accent
    } else {
        theme::text
    };
    let words = text(move || message.get().text).font_size(16.0).color(ink);
    let words = row()
        .padding_edges(Insets::horizontal(14.0) + Insets::vertical(9.0))
        .radius(18.0)
        .background(paper)
        .child(words);
    let copy_it = menu_item("Copy", move || copy(&message.get_untracked().text));
    let menu = context_menu(words).items([copy_it.icon(icons::COPY)]);

    let send_again = move || {
        let Message { id, text, .. } = message.get_untracked();
        chat.deliver(id, text);
    };
    let not_sent = move || {
        let words = button("Not sent. Try again").kind(ButtonKind::PlainDanger);
        words.small().on_tap(send_again).into()
    };
    let below = move || match message.get() {
        Message {
            state: State::OnItsWay,
            ..
        } => "On its way".to_owned(),
        Message { from, at, .. } if from == ME => at.time().to_string(),
        Message { from, at, .. } => format!("{from}, {}", at.time()),
    };
    column()
        .align(side)
        .gap(2.0)
        .padding_edges(Insets::horizontal(16.0) + Insets::vertical(4.0))
        .child(Element::from(menu).max_width(280.0))
        .child(caption(below))
        .child(show(move || message.get().state == State::Failed, not_sent))
}

fn writing(chat: Chat) -> Element {
    let draft = saved("draft", String::new());
    let send = move || {
        chat.send(draft.get_untracked().trim().to_owned());
        draft.set(String::new());
    };
    let is_blank = move || draft.with(|draft| draft.trim().is_empty());
    let field = multiline_text_field(draft).placeholder("Message");
    let field = field.min_lines(1).max_lines(5);
    let to_send = round_button(icons::SEND, "Send").on_tap(send);
    row()
        .align(Align::End)
        .gap(8.0)
        .child(column().flex(1.0).child(field))
        .child(to_send.disabled(is_blank))
}
