//! The services that need no permission.

use std::fs;
use std::path::PathBuf;

use aratu::components::{caption, list_row, switch};
use aratu::system::{
    cache_directory, copy, open_url, paste, persisted, pick_photos, secret, share, share_file,
};
use aratu::{Element, Fit, Haptic, Signal, column, haptic, image, on_cleanup, row, signal, spawn};

use crate::{Message, section};

const HAPTICS: [(&str, Haptic); 7] = [
    ("Selection", Haptic::Selection),
    ("Light", Haptic::Light),
    ("Medium", Haptic::Medium),
    ("Heavy", Haptic::Heavy),
    ("Success", Haptic::Success),
    ("Warning", Haptic::Warning),
    ("Error", Haptic::Error),
];

pub(crate) fn sections(message: Message) -> [Element; 5] {
    [disk(), sharing(), clipboard(message), photos(), vibration()]
}

fn disk() -> Element {
    let opened = persisted("opened", 0_u32);
    opened.update(|opened| *opened += 1);
    let is_on = persisted("switch", false);
    let count = list_row(move || format!("Opened {} times", opened.get()));
    let choice = list_row("A choice").trailing(switch(is_on).label("A choice"));
    let token = secret("token");
    let kept = list_row("A secret")
        .trailing(caption(move || {
            token.get().unwrap_or_else(|| "None yet".into())
        }))
        .on_tap(move || {
            token.update(|token| {
                *token = match token {
                    Some(_) => None,
                    None => Some(format!("since visit {}", opened.get_untracked())),
                }
            });
        });
    section(
        "Kept on the disk",
        [count.into(), choice.into(), kept.into()],
    )
}

fn sharing() -> Element {
    let rows = [
        list_row("Open a page").on_tap(|| open_url("https://www.rust-lang.org")),
        list_row("Share a link").on_tap(|| share("https://www.rust-lang.org")),
        list_row("Share a file").on_tap(|| {
            let path = cache_directory().join("Shopping list.txt");
            if fs::write(&path, "Coffee\nBread\nMangoes\n").is_ok() {
                share_file(path);
            }
        }),
    ];
    section("Links and sharing", rows.map(Element::from))
}

fn clipboard(message: Message) -> Element {
    let rows = [
        list_row("Copy a text").on_tap(move || {
            copy("Aratus pisonii");
            message.set(Some("Copied".into()));
        }),
        list_row("Paste").on_tap(move || {
            spawn(async move {
                let text = paste().await;
                message.set(Some(text.unwrap_or_else(|| "Nothing to paste".into())));
            });
        }),
    ];
    section("Clipboard", rows.map(Element::from))
}

fn photos() -> Element {
    let chosen: Signal<Vec<PathBuf>> = signal(Vec::new());
    on_cleanup(move || forget(&chosen.get_untracked()));
    let choose = list_row("Choose up to 6 photos").chevron().on_tap(move || {
        spawn(async move {
            let photos = pick_photos(6).await;
            if !photos.is_empty() {
                forget(&chosen.get_untracked());
                chosen.set(photos);
            }
        });
    });
    let count = caption(move || format!("{} chosen", chosen.with(Vec::len)));
    let thumbnails = row().wrap().gap(8.0).each(
        move || chosen.get(),
        PathBuf::clone,
        |path| image(path).size(96.0, 96.0).fit(Fit::Cover).radius(8.0),
    );
    let result = column()
        .padding(16.0)
        .gap(12.0)
        .child(count)
        .child(thumbnails);
    section("Photos", [choose.into(), result])
}

fn forget(photos: &[PathBuf]) {
    for photo in photos {
        let _ = fs::remove_file(photo);
    }
}

fn vibration() -> Element {
    let rows = HAPTICS.map(|(name, kind)| list_row(name).on_tap(move || haptic(kind)));
    section("Vibration", rows.map(Element::from))
}
