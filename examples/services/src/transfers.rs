//! A film that comes, and a picture that goes, while another app is open and after this one has ended.

use aratu::components::{list_row, progress_bar, text_field};
use aratu::images::{Format, blank, encode};
use aratu::net::Request;
use aratu::system::local_directory;
use aratu::transfers::{State, Transfer, download, transfers, upload};
use aratu::{Element, Insets, Keyboard, Rgba, Signal, column, signal};

use crate::{Message, section};

// © Blender Foundation, durian.blender.org
const FILM: &str = "https://download.blender.org/durian/trailer/sintel_trailer-480p.mp4";

pub(crate) fn away(message: Message) -> Element {
    let address = signal(FILM.to_owned());
    let bring = list_row("Bring a film from there").on_tap(move || {
        let file = local_directory().join("films/trailer.mp4");
        let film = download(address.get_untracked(), file);
        film.title("The trailer of Sintel").start();
    });
    let send = list_row("Send a picture there").on_tap(move || {
        let sea = blank([1_200, 900], Rgba::rgb(20, 90, 140));
        match encode(&sea, Format::Png) {
            Ok(sea) => {
                let form = Request::post(address.get_untracked(), "").part("title", "The sea");
                let sent = upload("A picture", form.file("photo", "sea.png", sea));
                sent.title("A picture of the sea").start();
            }
            Err(error) => message.set(Some(error.to_string())),
        }
    });
    let rows = [
        text_field(address)
            .label("Address")
            .keyboard(Keyboard::Url)
            .into(),
        bring.into(),
        send.into(),
        column().each(transfers, |transfer| transfer.name(), way_of),
    ];
    section("While the app is away", rows)
}

fn way_of(transfer: Signal<Transfer>) -> Element {
    let transfer = transfer.get_untracked();
    column()
        .child(
            list_row(transfer.name())
                .subtitle(move || told(transfer))
                .on_tap(move || go_on(transfer)),
        )
        .child(
            column()
                .padding_edges(Insets::horizontal(16.0) + Insets::bottom(12.0))
                .child(progress_bar(move || transfer.progress())),
        )
}

fn go_on(transfer: Transfer) {
    match transfer.state() {
        State::Idle | State::Stopped | State::Failed(_) => transfer.start(),
        State::Waiting | State::Going => transfer.stop(),
        State::Done => transfer.remove(),
    }
}

fn told(transfer: Transfer) -> String {
    let kilobytes = transfer.bytes().done / 1_000;
    match transfer.state() {
        State::Idle => "Tap to begin".into(),
        State::Waiting => format!("{kilobytes} kB, waits for the network"),
        State::Going => format!("{kilobytes} kB, tap to stop"),
        State::Stopped => format!("{kilobytes} kB, tap to go on"),
        State::Done => format!("{kilobytes} kB, tap to forget"),
        State::Failed(error) => error.to_string(),
    }
}
