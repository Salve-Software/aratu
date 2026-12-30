//! Files that the user picks for the app, one of the app that they keep, and a letter and a bill to read.

use std::fs;
use std::path::PathBuf;

use aratu::components::list_row;
use aratu::system::{cache_directory, open_file, pick_files, save_file};
use aratu::{Element, Stack, resumable, spawn};

use crate::bill::row_of_bill;
use crate::{Message, Screen, section};

pub(crate) fn files(message: Message, screens: Stack<Screen>) -> Element {
    let pick = resumable("files", move || async move {
        let files = pick_files(&["pdf", "text/*", "image/*"]).await;
        if !files.is_empty() {
            message.set(Some(files.iter().map(told).collect::<Vec<_>>().join(", ")));
        }
        for file in files {
            let _ = fs::remove_file(file);
        }
    });
    let row = list_row("Pick files").subtitle("PDF, texts and pictures");
    let pick = row.chevron().on_tap(move || pick.start());
    let keep = list_row("Keep a shopping list").on_tap(move || {
        let list = cache_directory().join("Shopping list.txt");
        if fs::write(&list, "Coffee\nBread\nMangoes\n").is_ok() {
            spawn(async move {
                let is_kept = save_file(&list).await;
                message.set(Some(if is_kept { "Kept" } else { "Not kept" }.into()));
            });
        }
    });
    let look = list_row("Look at a letter").subtitle("As the phone shows it");
    let look = look.chevron().on_tap(move || {
        let letter = cache_directory().join("Letter.txt");
        if fs::write(&letter, "Dear Ana,\nthe boat is ready.\n").is_ok() {
            spawn(async move {
                if !open_file(&letter).await {
                    message.set(Some("No app shows a letter".into()));
                }
            });
        }
    });
    let bill = row_of_bill(message, screens);
    section("Files", [pick.into(), keep.into(), look.into(), bill])
}

fn told(file: &PathBuf) -> String {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let bytes = fs::metadata(file).map_or(0, |file| file.len());
    format!("{name} of {bytes} bytes")
}
