//! A picture with the screens of an app side by side, for whoever made it to look at.

use std::fs;

use aratu_ui::{Image, Rgba, images};

use crate::shorten::PICTURES;

const COLUMNS: usize = 6;
const MOST: usize = 2 * COLUMNS;
const GAP: u32 = 12;
const PAPER: Rgba = Rgba::rgb(128, 128, 128);

#[derive(Debug, Default)]
pub(crate) struct Sheet {
    screens: Vec<Image>,
}

impl Sheet {
    pub(crate) fn has_room(&self) -> bool {
        self.screens.len() < MOST
    }

    pub(crate) fn add(&mut self, screen: Image) {
        let is_new = |other: &Image| other.pixels() != screen.pixels();
        if self.screens.iter().all(is_new) {
            self.screens.push(screen);
        }
    }

    pub(crate) fn write(&self, name: &str) -> Option<String> {
        let first = self.screens.first()?;
        let [wide, tall] = [first.width() + GAP, first.height() + GAP];
        let columns = self.screens.len().min(COLUMNS) as u32;
        let rows = self.screens.len().div_ceil(COLUMNS) as u32;
        let paper = images::blank([columns * wide + GAP, rows * tall + GAP], PAPER);
        let sheet = self.screens.iter().enumerate();
        let sheet = sheet.fold(paper, |sheet, (number, screen)| {
            let [column, row] = [number % COLUMNS, number / COLUMNS].map(|it| it as u32);
            let at = [column * wide + GAP, row * tall + GAP].map(|it| it as i32);
            images::draw_over(&sheet, screen, at, [screen.width(), screen.height()])
        });
        let file = images::encode(&sheet, images::Format::Png).ok()?;
        let path = format!("{PICTURES}/{name}-screens.png");
        fs::create_dir_all(PICTURES).ok()?;
        fs::write(&path, file).ok()?;
        Some(path)
    }
}
