//! Files that the user picks for the app, and one of the app that they keep.

use std::fs;
use std::path::PathBuf;

use aratu::components::list_row;
use aratu::system::{cache_directory, pick_files, save_file};
use aratu::{Element, spawn};

use crate::{Message, section};

pub(crate) fn files(message: Message) -> Element {
    let pick = list_row("Pick files").subtitle("PDF, texts and pictures");
    let pick = pick.chevron().on_tap(move || {
        spawn(async move {
            let files = pick_files(&["pdf", "text/*", "image/*"]).await;
            if !files.is_empty() {
                message.set(Some(files.iter().map(told).collect::<Vec<_>>().join(", ")));
            }
            for file in files {
                let _ = fs::remove_file(file);
            }
        });
    });
    let keep = list_row("Keep a shopping list").on_tap(move || {
        let list = cache_directory().join("Shopping list.txt");
        if fs::write(&list, "Coffee\nBread\nMangoes\n").is_ok() {
            spawn(async move {
                let is_kept = save_file(&list).await;
                message.set(Some(if is_kept { "Kept" } else { "Not kept" }.into()));
            });
        }
    });
    section("Files", [pick.into(), keep.into()])
}

fn told(file: &PathBuf) -> String {
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let bytes = fs::metadata(file).map_or(0, |file| file.len());
    format!("{name} of {bytes} bytes")
}
