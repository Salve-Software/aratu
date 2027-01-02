//! Whatever a margin that follows did before, it is painted as one that never changed.

use aratu_scene::{Image, Scene};

use super::super::seeds;
use super::piles::Random;
use super::{Painted, painted_at};
use crate::host::flush;
use crate::{Element, Fit, Insets, Rgba, Signal, column, image, mount, show, signal, text};

const WINDOW: [f32; 2] = [90.0, 300.0];
const SHIFT: [f32; 2] = [14.0, 26.0];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Plain,
    Written,
    Photo,
    Moving,
    Absolute,
    Shown,
}

#[derive(Clone, Debug, PartialEq)]
struct Piece {
    id: u8,
    kind: Kind,
    margins: [f32; 2],
    follows: bool,
    is_relative: bool,
    inside: Vec<Piece>,
}

// Less than it is high, as what is in the flow has no order where it overlaps.
fn margins(random: &mut Random) -> [f32; 2] {
    [[0.0, 0.0, 5.0, -12.0, -30.0], [0.0, 0.0, 0.0, 4.0, -10.0]]
        .map(|some| some[random.below(5) as usize])
}

fn piece(random: &mut Random, last_id: &mut u8, depth: u32) -> Piece {
    use Kind::{Absolute, Moving, Photo, Plain, Shown, Written};
    *last_id += 1;
    let id = *last_id;
    let kind = [Plain, Written, Photo, Moving, Absolute, Shown][random.below(6) as usize];
    let has_room = depth > 0 && !matches!(kind, Photo);
    let count = if has_room { random.below(3) } else { 0 };
    let inside = (0..count).map(|_| piece(random, last_id, depth - 1));
    Piece {
        id,
        kind,
        inside: inside.collect(),
        margins: margins(random),
        follows: random.below(2) == 0,
        is_relative: random.below(3) == 0,
    }
}

fn for_each(pieces: &mut [Piece], act: &mut impl FnMut(&mut Piece)) {
    for piece in pieces {
        act(piece);
        for_each(&mut piece.inside, act);
    }
}

fn margins_of(pieces: &[Piece], id: u8) -> Option<Insets> {
    let itself = pieces.iter().find(|piece| piece.id == id);
    let margins = itself.map(|piece| {
        let [top, bottom] = piece.margins;
        Insets {
            top,
            bottom,
            ..Insets::default()
        }
    });
    let mut others = pieces.iter().map(|piece| &piece.inside);
    margins.or_else(|| others.find_map(|inside| margins_of(inside, id)))
}

fn placed(piece: &Piece, all: Signal<Vec<Piece>>, is_plain: bool) -> Element {
    let (id, color) = (piece.id, Rgba::rgb(piece.id, 100, 200));
    let texel = Image::new(1, 1, color.0.to_vec()).expect("one texel");
    let body = match piece.kind {
        Kind::Photo => image(texel).fit(Fit::Fill),
        _ => column().background(color),
    };
    let body = match piece.kind {
        Kind::Moving => body.offset(SHIFT),
        Kind::Absolute => body.absolute().left(30.0).top(20.0).width(40.0),
        _ => body,
    };
    let body = if piece.is_relative {
        body.relative()
    } else {
        body
    };
    let inside = piece.inside.iter();
    let inside = inside.map(|piece| element(piece, all, is_plain));
    let body = body.padding(4.0).min_height(44.0).shrink(0.0);
    let body = body.children(inside);
    let body = match piece.kind {
        Kind::Written => body.child(text("MM").font_size(20.0).color(color)),
        _ => body,
    };
    let margins = move || all.with(|all| margins_of(all, id).unwrap_or_default());
    if piece.follows && !is_plain {
        body.margin_edges(margins)
    } else {
        body.margin_edges(margins())
    }
}

fn element(piece: &Piece, all: Signal<Vec<Piece>>, is_plain: bool) -> Element {
    if !matches!(piece.kind, Kind::Shown) {
        return placed(piece, all, is_plain);
    }
    let piece = piece.clone();
    show(|| true, move || placed(&piece, all, is_plain))
}

fn mounted(pieces: &[Piece], all: Signal<Vec<Piece>>, is_plain: bool) -> Scene {
    let inside = pieces.iter().map(|piece| element(piece, all, is_plain));
    let root = column().fill().padding(8.0).children(inside);
    let mut scene = Scene::new();
    mount(&mut scene, root, WINDOW[0], WINDOW[1], 1.0);
    scene
}

fn seen(scene: &Scene) -> Vec<Painted> {
    let steps = |to: f32| {
        (0..)
            .map(|at| at as f32 * 7.0 + 0.5)
            .take_while(move |at| *at < to)
    };
    let points = steps(WINDOW[1]).flat_map(|y| steps(WINDOW[0]).map(move |x| [x, y]));
    points.map(|[x, y]| painted_at(scene, x, y)).collect()
}

#[test]
fn a_margin_that_follows_is_painted_as_a_plain_one_whatever_it_did_before() {
    for seed in seeds(150) {
        let (mut random, mut last_id) = (Random::new(seed), 0);
        let pieces = (0..3).map(|_| piece(&mut random, &mut last_id, 2));
        let mut pieces: Vec<Piece> = pieces.collect();
        let all = signal(pieces.clone());
        let mut scene = mounted(&pieces, all, false);
        let mut steps = vec![(pieces.clone(), seen(&scene))];
        for _ in 0..6 {
            for_each(&mut pieces, &mut |piece| {
                if piece.follows && random.below(2) == 0 {
                    piece.margins = margins(&mut random);
                }
            });
            all.set(pieces.clone());
            flush::flush(&mut scene, WINDOW[0], WINDOW[1], 1.0);
            steps.push((pieces.clone(), seen(&scene)));
        }
        for (step, (pieces, followed)) in steps.into_iter().enumerate() {
            let plain = seen(&mounted(&pieces, signal(pieces.clone()), true));
            assert_eq!(followed, plain, "seed {seed}, step {step}: {pieces:#?}");
        }
    }
}
