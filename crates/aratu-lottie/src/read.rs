//! Reads a Lottie file, and lists what it contains that is not drawn.

mod extent;
mod layers;
mod moments;
mod pictures;
mod shapes;
mod texts;

use std::collections::HashMap;

use thiserror::Error;

use crate::json::{Json, Value};
use crate::model::{Mark, Movie, NameId};

const LARGEST_FILE: usize = 32 << 20;
const LARGEST_SIDE: f32 = 100_000.0;
const RATES: [f32; 2] = [0.01, 1_000.0];
const MOST_LAYERS: usize = 4_096;
const MOST_NOTES: usize = 100;

/// Why a file cannot be shown.
#[derive(Clone, Debug, Error, PartialEq, Eq)]
pub enum Error {
    #[error("it is not JSON")]
    NoJson,
    #[error("it is a .lottie archive: use the JSON file inside of it")]
    Archive,
    #[error("it has no valid `{0}`, so it is not a Lottie file")]
    Missing(&'static str),
    #[error(
        "it is larger than 32 MB, shows more than {MOST_LAYERS} layers, or nests compositions too deeply"
    )]
    TooLarge,
    #[error("it could not be downloaded: {0}")]
    Unreachable(String),
}

#[derive(Default)]
struct Reading<'j> {
    movie: Movie,
    slots: Option<Value<'j>>,
    ids_of_names: HashMap<String, NameId>,
    comps: HashMap<String, usize>,
    pictures: HashMap<String, usize>,
    texels_of_pictures: usize,
    letters: texts::Letters<'j>,
    texts_read: usize,
    layer: NameId,
    layers_read: usize,
}

pub(crate) fn read(file: &[u8]) -> Result<Movie, Error> {
    if file.starts_with(b"PK") {
        return Err(Error::Archive);
    }
    if file.len() > LARGEST_FILE {
        return Err(Error::TooLarge);
    }
    let text = std::str::from_utf8(file).map_err(|_| Error::NoJson)?;
    let json = Json::read(text.trim_start_matches('\u{feff}')).ok_or(Error::NoJson)?;
    let root = json.root();
    let number = |name: &'static str| {
        let number = root.get(name).and_then(Value::number);
        number.ok_or(Error::Missing(name))
    };
    let side = |name| {
        let side = number(name)?;
        let is_one = side > 0.0 && side <= LARGEST_SIDE;
        is_one.then_some(side).ok_or(Error::Missing(name))
    };
    let mut reading = Reading {
        slots: root.get("slots"),
        letters: texts::Letters::new(root),
        ..Reading::default()
    };
    reading.movie.size = [side("w")?, side("h")?];
    let [slowest, fastest] = RATES;
    reading.movie.rate = Some(number("fr")?)
        .filter(|rate| (slowest..=fastest).contains(rate))
        .ok_or(Error::Missing("fr"))?;
    let [first, end] = [number("ip")?, number("op")?].map(moments::within_reach);
    reading.movie.frames = [first, end.max(first + 1.0)];
    reading.movie.names.push(String::new());
    reading.movie.marks = marks(root);
    let layers = root.get("layers").filter(|layers| layers.is_array());
    let layers = layers.ok_or(Error::Missing("layers"))?;
    reading.assets(root)?;
    reading.movie.layers = reading.layers(layers)?;
    reading.movie.layers_shown = extent::layers_shown(&reading.movie)?;
    reading.movie.bytes = file.len();
    Ok(reading.movie)
}

pub(crate) fn peek_size(file: &[u8]) -> Option<[f32; 2]> {
    const NEAR_THE_START: usize = 512;
    let start = &file[..file.len().min(NEAR_THE_START)];
    let start = start.utf8_chunks().next()?.valid();
    let (mut depth, mut is_text, mut is_escaped) = (0, false, false);
    let of_the_file = start.chars().filter(|letter| {
        let is_own = depth == 1;
        match letter {
            _ if is_escaped => is_escaped = false,
            '\\' => is_escaped = true,
            '"' => is_text = !is_text,
            '{' | '[' if !is_text => depth += 1,
            '}' | ']' if !is_text => depth -= 1,
            _ => {}
        }
        is_own
    });
    let of_the_file: String = of_the_file.collect();
    let side = |name: &str| {
        let (_, after) = of_the_file.split_once(name)?;
        let after = after.trim_start().strip_prefix(':')?;
        aratu_vector::numbers::leading_number(after.trim_start())
    };
    let size = [side("\"w\"")?, side("\"h\"")?];
    size.iter()
        .all(|side| *side > 0.0 && *side <= LARGEST_SIDE)
        .then_some(size)
}

fn marks(root: Value) -> Vec<Mark> {
    let marks = root.get("markers").into_iter().flat_map(Value::items);
    let marks = marks.filter_map(|mark| {
        let name = mark.get("cm")?.text()?.trim().to_owned();
        let from = mark.get("tm").and_then(moments::number)?;
        let length = mark.get("dr").and_then(moments::number);
        Some(Mark {
            name,
            frames: [from, from + length.unwrap_or(0.0).max(0.0)],
        })
    });
    marks.collect()
}

impl<'j> Reading<'j> {
    fn assets(&mut self, root: Value<'j>) -> Result<(), Error> {
        let assets = root.get("assets").into_iter().flat_map(Value::items);
        let mut comps = Vec::new();
        for asset in assets {
            let Some(id) = asset.get("id").and_then(Value::text) else {
                continue;
            };
            if let Some(layers) = asset.get("layers") {
                self.comps.insert(id.into_owned(), comps.len());
                comps.push(layers);
            } else if asset.get("p").is_some() {
                let picture = self.picture(asset, &id);
                self.pictures
                    .insert(id.into_owned(), self.movie.pictures.len());
                self.movie.pictures.push(picture);
            }
        }
        for layers in comps {
            let layers = self.layers(layers)?;
            self.movie.comps.push(layers);
        }
        Ok(())
    }

    fn name(&mut self, of: Value) -> NameId {
        let name = of.get("nm").and_then(Value::text).unwrap_or_default();
        self.id_of(&name)
    }

    fn id_of(&mut self, name: &str) -> NameId {
        if name.is_empty() {
            return 0;
        }
        if let Some(id) = self.ids_of_names.get(name) {
            return *id;
        }
        let id = self.movie.names.len() as NameId;
        self.movie.names.push(name.to_owned());
        self.ids_of_names.insert(name.to_owned(), id);
        id
    }

    // Adds to what is not drawn, with the name of the current layer.
    fn note(&mut self, what: &str) {
        let what = match self.movie.name(self.layer) {
            "" => what.to_owned(),
            name => format!("layer “{name}”: {what}"),
        };
        let notes = &mut self.movie.not_drawn;
        if notes.len() < MOST_NOTES && !notes.contains(&what) {
            notes.push(what);
        }
    }
}
