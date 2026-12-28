//! A picture of an element that is not on the screen, which leaves the app.

use std::io;
use std::path::PathBuf;

use aratu::components::{caption, heading, list_row, theme};
use aratu::images::picture;
use aratu::system::{cache_directory, copy_image, save_to_photos, share_file};
use aratu::{Element, column, row, spawn, text};

use crate::{Message, section};

fn ticket() -> Element {
    let stop = |name, time| {
        row()
            .gap(24.0)
            .child(text(name).grow(1.0))
            .child(text(time))
    };
    column()
        .padding(24.0)
        .gap(12.0)
        .background(theme::surface)
        .child(heading("Lagoon boat"))
        .child(row().height(1.0).background(theme::border))
        .child(stop("Village pier", "9:40"))
        .child(stop("Sandbar", "10:15"))
        .child(caption("Seat 7, on the left"))
}

async fn file_of_ticket() -> io::Result<PathBuf> {
    let file = cache_directory().join("Ticket.png");
    picture(320.0, ticket).save_to(&file).await?;
    Ok(file)
}

pub(crate) fn pictures(message: Message) -> Element {
    let tell = move |told: &str| message.set(Some(told.to_owned()));
    let share = list_row("Share a ticket").on_tap(|| {
        spawn(async {
            if let Ok(file) = file_of_ticket().await {
                share_file(file);
            }
        });
    });
    let copy = list_row("Copy a ticket").on_tap(move || {
        spawn(async move {
            if let Ok(file) = file_of_ticket().await {
                copy_image(file);
                tell("Copied");
            }
        });
    });
    let save = list_row("Save a ticket").on_tap(move || {
        spawn(async move {
            let is_saved = match file_of_ticket().await {
                Ok(file) => save_to_photos(file).await,
                Err(_) => false,
            };
            tell(if is_saved {
                "Among your photos"
            } else {
                "Not saved"
            });
        });
    });
    section("A ticket", [share.into(), copy.into(), save.into()])
}
