mod alike;
mod damaged;
mod painted;
mod shown;
mod sprites;
mod texts;
mod timings;
mod ways;

use std::sync::Arc;

use aratu_vector::bounds::wider;
use aratu_vector::{Affine, Drawing, Group, Item, Paint, Shape, Stencil, StencilKind, push_rect};

use crate::model::Movie;
use crate::paint::{Painter, Place};
use crate::read::{peek_size, read};
use crate::split::split;
use crate::sprite::Sprite;
use crate::stage::{ROOT, Stage};

pub(crate) fn movie(size: [u32; 2], more: &str) -> Movie {
    let [width, height] = size;
    let file = format!(
        r#"{{"v":"5.7.4","fr":10,"ip":0,"op":100,"w":{width},"h":{height},"nm":"test",{more}}}"#
    );
    read(file.as_bytes()).unwrap_or_else(|error| panic!("{error}: {file}"))
}

pub(crate) const PLAYED: [f32; 2] = [0.0, 99.99];

pub(crate) fn taken_apart(movie: Arc<Movie>) -> (Stage, Vec<Sprite>) {
    let (mut stage, nodes) = Stage::new(movie, PLAYED, Vec::new());
    let sprites = split(&mut stage, nodes);
    (stage, sprites)
}

fn painted_whole(movie: Arc<Movie>, time: f32) -> Picture {
    let (stage, nodes) = Stage::new(movie, PLAYED, Vec::new());
    let moment = stage.at(time);
    let mut painter = Painter::new(&stage, &moment, &[]);
    let map = Affine::default();
    let items = painter.nodes(&nodes, Place { within: ROOT, map });
    Picture::of(&painter.finish(items, stage.movie.size))
}

fn cut_to_its_picture(items: Vec<Item>, sprite: &Sprite, there: &Affine) -> Vec<Item> {
    let two_pixels = there.stretch().map(|by| 2.0 / by.max(0.01));
    let ([low, high], mut steps) = (wider(sprite.bounds, two_pixels), Vec::new());
    let size = [high[0] - low[0], high[1] - low[1]];
    push_rect(low, size, [0.0; 2], &mut steps);
    let inside = Shape {
        steps,
        map: *there,
        stroke: None,
        even_odd: false,
        paint: Paint::Ink,
        opacity: 1.0,
    };
    let stencil = Stencil {
        items: vec![Item::Shape(inside)],
        kind: StencilKind::Alpha,
        is_inverted: false,
    };
    vec![Item::Group(Group {
        stencils: vec![stencil],
        ..Group::new(items)
    })]
}

fn painted_in_parts(movie: Arc<Movie>, time: f32) -> Picture {
    let (stage, sprites) = taken_apart(movie);
    let moment = stage.at(time);
    let mut painter = Painter::new(&stage, &moment, &[]);
    let parts = sprites.iter().map(|sprite| {
        let there = stage.map(&moment, sprite.space, ROOT);
        let items = painter.sprite(sprite, there);
        let items = if sprite.is_still {
            cut_to_its_picture(items, sprite, &there)
        } else {
            items
        };
        Item::Group(Group {
            area: sprite.clip,
            opacity: stage.opacity(&moment, sprite.veil.as_ref()),
            ..Group::new(items)
        })
    });
    let parts = parts.collect();
    Picture::of(&painter.finish(parts, stage.movie.size))
}

pub(crate) fn picture_at(movie: Movie, time: f32) -> Picture {
    let movie = Arc::new(movie);
    let whole = painted_whole(Arc::clone(&movie), time);
    let in_parts = painted_in_parts(movie, time);
    let off = whole
        .texels
        .iter()
        .flatten()
        .zip(in_parts.texels.iter().flatten());
    let most = off.map(|(one, other)| one.abs_diff(*other)).max();
    assert!(most <= Some(2), "its parts are off by {most:?} at {time}");
    whole
}

pub(crate) struct Picture {
    width: usize,
    texels: Vec<[u8; 4]>,
}

impl Picture {
    pub(crate) fn of(drawing: &Drawing) -> Self {
        let pixels = drawing.size.map(|side| side as u32);
        Self {
            width: pixels[0] as usize,
            texels: drawing.paint(pixels).as_chunks::<4>().0.to_vec(),
        }
    }

    pub(crate) fn at(&self, [x, y]: [usize; 2]) -> [u8; 4] {
        self.texels[y * self.width + x]
    }

    // The first letter of the color of each pixel, small if it is translucent, and a dot if it is clear.
    pub(crate) fn rows(&self) -> Vec<String> {
        let letter = |texel: &[u8; 4]| {
            let [red, green, blue, alpha] = *texel;
            let on = [red, green, blue].map(|channel| channel > alpha / 2);
            let name = match on {
                _ if alpha < 8 => return '.',
                [true, false, false] => 'R',
                [false, true, false] => 'G',
                [false, false, true] => 'B',
                [true, true, false] => 'Y',
                [true, false, true] => 'M',
                [false, true, true] => 'C',
                [true, true, true] => 'W',
                [false, false, false] => 'K',
            };
            if alpha > 247 {
                name
            } else {
                name.to_ascii_lowercase()
            }
        };
        let rows = self.texels.chunks_exact(self.width);
        rows.map(|row| row.iter().map(letter).collect()).collect()
    }
}

#[test]
fn the_size_at_the_start_is_that_of_the_file_and_not_of_something_in_it() {
    let peek = |file: &str| peek_size(file.as_bytes());
    let size = Some([40.0, 30.0]);
    let with_a_note = r#"{"v":"5","meta":{"w":1,"a":"}"},"w":40,"h" : 30.0,"layers":["#;
    assert_eq!(peek(with_a_note), size);
    let sorted = r#"{"assets":[{"h":9,"w":9}],"h":30,"nm":"a \"w\"","w":40}"#;
    assert_eq!(peek(sorted), size);
    assert_eq!(peek(r#"{"assets":[{"w":9,"h":9},"#), None);
}

#[test]
fn a_file_that_cannot_be_shown_says_why() {
    let error = |file: &str| read(file.as_bytes()).expect_err(file).to_string();
    assert_eq!(error("tides"), "it is not JSON");
    assert!(error("PK\u{3}\u{4}").contains("archive"));
    assert_eq!(
        error("{}"),
        "it has no valid `w`, so it is not a Lottie file"
    );
    let no_layers = r#"{"w":1,"h":1,"fr":1,"ip":0,"op":1}"#;
    assert!(error(no_layers).contains("`layers`"));
    let flat = r#"{"w":0,"h":1,"fr":1,"ip":0,"op":1,"layers":[]}"#;
    assert!(error(flat).contains("`w`"));
}
