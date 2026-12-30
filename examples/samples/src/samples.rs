//! The samples. Each has a file, which is also what `aratu docs` prints with its topic.

mod album;
mod board;
mod cards;
mod chart;
mod chat;
mod clips;
mod club;
mod comments;
mod crossing;
mod diary;
mod episode;
mod films;
mod form;
mod header;
mod ink;
mod logbook;
mod phone_number;
mod places;
mod poster;
mod questions;
mod receipt;
mod rows;
mod search;
mod server;
mod shared;
mod sign_in;
mod sleep;
mod spending;
mod stars;
pub(crate) mod trip;
mod wall;
mod weather;

use aratu::prelude::*;

#[derive(Clone, Copy)]
pub(crate) struct Sample {
    pub(crate) name: &'static str,
    pub(crate) build: fn() -> Element,
}

const fn sample(name: &'static str, build: fn() -> Element) -> Sample {
    Sample { name, build }
}

pub(crate) const SAMPLES: [Sample; 32] = [
    sample("Poster", poster::sample),
    sample("Rows", rows::sample),
    sample("Board", board::sample),
    sample("Album", album::sample),
    sample("Form", form::sample),
    sample("Sign in", sign_in::sample),
    sample("Phone number", phone_number::sample),
    sample("Trip", trip::sample),
    sample("Server", server::sample),
    sample("Chat", chat::sample),
    sample("Search", search::sample),
    sample("Logbook", logbook::sample),
    sample("Cards", cards::sample),
    sample("Questions", questions::sample),
    sample("Shared", shared::sample),
    sample("Chart", chart::sample),
    sample("Ink", ink::sample),
    sample("Stars", stars::sample),
    sample("Wall", wall::sample),
    sample("Episode", episode::sample),
    sample("Clips", clips::sample),
    sample("Films", films::sample),
    sample("Header", header::sample),
    sample("Diary", diary::sample),
    sample("Club", club::sample),
    sample("Receipt", receipt::sample),
    sample("Places", places::sample),
    sample("Spending", spending::sample),
    sample("Sleep", sleep::sample),
    sample("Weather", weather::sample),
    sample("Comments", comments::sample),
    sample("Crossing", crossing::sample),
];
