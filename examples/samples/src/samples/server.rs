//! What a server knows, and what the disk has of it until the server answers, or when it does not.

use aratu::components::{
    body, button, caption, heading, list_row, page, refreshable, spinner, theme,
};
use aratu::net::Result;
use aratu::system::persisted;
use aratu::{Element, Signal, TextAlign, column, fetch, list_of, one_of, show, signal, spawn};
use serde::{Deserialize, Serialize};

const ADDRESS: &str = "https://tides.example/harbors.json";

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Harbor {
    id: u32,
    name: String,
    level: f32,
}

#[derive(Clone, PartialEq)]
enum State {
    Loading,
    Failed,
    Empty,
    There,
}

#[derive(Clone, Copy)]
struct Harbors {
    known: Signal<Option<Vec<Harbor>>>,
    error: Signal<Option<String>>,
    is_loading: Signal<bool>,
}

impl Harbors {
    fn load(self) {
        self.is_loading.set(true);
        spawn(async move {
            match request().await {
                Ok(harbors) => {
                    self.known.set(Some(harbors));
                    self.error.set(None);
                }
                Err(error) => self.error.set(Some(error.to_string())),
            }
            self.is_loading.set(false);
        });
    }

    fn state(self) -> State {
        match self.known.with(|known| known.as_ref().map(Vec::len)) {
            Some(0) => State::Empty,
            Some(_) => State::There,
            None if self.error.with(Option::is_some) => State::Failed,
            None => State::Loading,
        }
    }
}

async fn request() -> Result<Vec<Harbor>> {
    fetch(ADDRESS).await?.ok()?.json()
}

pub(crate) fn sample() -> Element {
    let harbors = Harbors {
        known: persisted("harbors", None),
        error: signal(None),
        is_loading: signal(false),
    };
    harbors.load();
    let shown = one_of(
        move || harbors.state(),
        move |state| match state {
            State::Loading => column().center().child(spinner()),
            State::Failed => message("The server does not answer", "Try again", harbors),
            State::Empty => message("There are no harbors yet", "Look again", harbors),
            State::There => list(harbors),
        },
    );
    page("Harbors").filled_by(shown).into()
}

fn message(title: &'static str, action: &str, harbors: Harbors) -> Element {
    let reason = move || Some(format!("Reason: {}", harbors.error.get()?));
    let again = button(action).busy(harbors.is_loading);
    column()
        .center()
        .gap(12.0)
        .padding(32.0)
        .child(heading(title).text_align(TextAlign::Center))
        .child(caption(reason).text_align(TextAlign::Center))
        .child(again.on_tap(move || harbors.load()))
}

fn list(harbors: Harbors) -> Element {
    let is_offline = move || harbors.error.with(Option::is_some);
    let notice = || {
        let words = body("No answer. This is from the last time.").font_size(14.0);
        words.padding(12.0).background(theme::field)
    };
    let known = move || harbors.known.get().unwrap_or_default();
    let rows = list_of(known, |harbor| harbor.id, harbor_row);
    let rows = refreshable(rows, harbors.is_loading, move || harbors.load());
    column().child(show(is_offline, notice)).child(rows)
}

fn harbor_row(harbor: Signal<Harbor>) -> Element {
    let level = move || format!("{:.1} m", harbor.get().level);
    let row = list_row(move || harbor.get().name).trailing(body(level));
    row.into()
}
