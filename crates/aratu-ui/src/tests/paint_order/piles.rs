use aratu_scene::{Image, Scene};

use super::{Painted, painted_at};
use crate::host::flush;
use crate::{Element, Fit, Rgba, Signal, column, image, mount, row, show, signal, text};

const SIDE: f32 = 120.0;
const SHIFT: [f32; 2] = [30.0, -25.0];

#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Plain,
    Written,
    Photo,
    Moving,
    Faded,
    Shown,
}

#[derive(Clone, Debug, PartialEq)]
struct Piece {
    id: u8,
    kind: Kind,
    at: [f32; 4],
    is_there: bool,
    inside: Vec<Piece>,
}

pub(super) struct Random(u32);

impl Random {
    pub(super) fn new(seed: u32) -> Self {
        Self(seed)
    }

    pub(super) fn below(&mut self, limit: u32) -> u32 {
        self.0 = self.0.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (self.0 >> 16) % limit
    }

    fn area(&mut self) -> [f32; 4] {
        [80, 80, 60, 60].map(|most| (self.below(most) + most / 6) as f32)
    }

    fn piece(&mut self, last_id: &mut u8, depth: u32) -> Piece {
        use Kind::{Faded, Moving, Photo, Plain, Shown, Written};
        *last_id += 1;
        let id = *last_id;
        let kinds = [Plain, Written, Written, Photo, Photo, Moving, Faded, Shown];
        let children = if depth > 0 { self.below(3) } else { 0 };
        let inside = (0..children).map(|_| self.piece(last_id, depth - 1));
        Piece {
            id,
            inside: inside.collect(),
            kind: kinds[self.below(8) as usize],
            at: self.area(),
            is_there: self.below(4) > 0,
        }
    }
}

impl Piece {
    fn is_mounted(&self) -> bool {
        self.kind != Kind::Shown || self.is_there
    }
}

fn find(pieces: &[Piece], id: u8) -> Option<&Piece> {
    let one = |piece| find(std::slice::from_ref(piece), id);
    let itself = pieces.iter().find(|piece| piece.id == id);
    itself.or_else(|| {
        pieces
            .iter()
            .find_map(|piece| piece.inside.iter().find_map(one))
    })
}

fn color(id: u8) -> Rgba {
    Rgba::rgb(id, 100, 200)
}

fn placed(piece: &Piece, pile: Signal<Vec<Piece>>) -> Element {
    let id = piece.id;
    let [left, top, width, height] = [0, 1, 2, 3]
        .map(|side| move || pile.with(|pile| find(pile, id).map_or(0.0, |piece| piece.at[side])));
    let texel = Image::new(1, 1, color(id).0.to_vec()).expect("one texel");
    let body = match piece.kind {
        Kind::Photo => image(texel).fit(Fit::Fill),
        _ => row().background(color(id)),
    };
    let body = match piece.kind {
        Kind::Moving => body.offset(SHIFT),
        Kind::Faded => body.opacity(0.5),
        _ => body,
    };
    let inside = piece.inside.iter().map(|piece| element(piece, pile));
    let body = body.children(inside);
    let body = match piece.kind {
        Kind::Written => body.child(text("MMMM").font_size(30.0).color(color(id))),
        _ => body,
    };
    body.absolute()
        .left(left)
        .top(top)
        .width(width)
        .height(height)
}

fn element(piece: &Piece, pile: Signal<Vec<Piece>>) -> Element {
    if piece.kind != Kind::Shown {
        return placed(piece, pile);
    }
    let piece = piece.clone();
    let id = piece.id;
    let is_there = move || pile.with(|pile| find(pile, id).is_some_and(|piece| piece.is_there));
    show(is_there, move || placed(&piece, pile))
}

fn pieces_under<'a>(pieces: &'a [Piece], [x, y]: [f32; 2], under: &mut Vec<&'a Piece>) {
    for piece in pieces.iter().filter(|piece| piece.is_mounted()) {
        let [left, top, width, height] = piece.at;
        let [across, down] = if piece.kind == Kind::Moving {
            SHIFT
        } else {
            [0.0, 0.0]
        };
        let [x, y] = [x - left - across, y - top - down];
        if (0.0..width).contains(&x) && (0.0..height).contains(&y) {
            under.push(piece);
        }
        pieces_under(&piece.inside, [x, y], under);
    }
}

fn outline(pieces: &[Piece], depth: usize) -> String {
    let line = |piece: &Piece| {
        let Piece { id, kind, at, .. } = piece;
        let there = if piece.is_mounted() { "" } else { "not there" };
        let inside = outline(&piece.inside, depth + 1);
        format!(
            "\n{:depth$}{id} {kind:?} {at:?} {there}{inside}",
            "",
            depth = 2 * depth
        )
    };
    pieces.iter().map(line).collect()
}

fn check(scene: &Scene, pieces: &[Piece], what: &str) {
    let steps = || (0..32_u8).map(|at| f32::from(at) * 5.0 + 2.5);
    for (x, y) in steps().flat_map(|y| steps().map(move |x| (x, y))) {
        let mut under = Vec::new();
        pieces_under(pieces, [x, y], &mut under);
        let painted = match painted_at(scene, x, y) {
            Painted::Nothing => None,
            Painted::Box(Rgba([id, ..])) | Painted::Picture(Rgba([id, ..])) => Some(id),
            Painted::Letter(Rgba([id, ..])) if under.iter().any(|piece| piece.id == id) => Some(id),
            Painted::Letter(_) => continue,
        };
        let expected = under.last().map(|piece| piece.id);
        let outline = || outline(pieces, 0);
        assert_eq!(painted, expected, "at {x}, {y} after {what}:{}", outline());
    }
}

fn change(pieces: &mut Vec<Piece>, random: &mut Random, last_id: &mut u8) -> &'static str {
    let at = random.below(pieces.len() as u32) as usize;
    let inside = random.below(3) as usize;
    let depth = pieces[at].inside.len();
    match random.below(6) {
        0 => {
            pieces.insert(at, random.piece(last_id, 2));
            "a piece comes"
        }
        1 if pieces.len() > 2 => {
            pieces.remove(at);
            "a piece leaves"
        }
        2 => {
            let piece = pieces.remove(at);
            pieces.push(piece);
            "a piece goes to the top"
        }
        3 if inside < depth => {
            pieces[at].inside[inside].at = random.area();
            "a piece inside moves"
        }
        4 if inside < depth => {
            pieces[at].inside[inside].is_there ^= true;
            "a piece inside comes or leaves"
        }
        _ => {
            pieces[at].at = random.area();
            pieces[at].is_there ^= true;
            "a piece moves"
        }
    }
}

#[test]
fn piles_are_painted_in_the_order_of_the_tree_whatever_changes() {
    for seed in 0..300 {
        let mut random = Random::new(seed);
        let mut last_id = 0;
        let mut pieces: Vec<Piece> = (0..4).map(|_| random.piece(&mut last_id, 2)).collect();
        let pile = signal(pieces.clone());
        let root = column().fill().each_once(
            move || pile.get(),
            |piece| piece.id,
            move |piece| element(&piece, pile),
        );
        let mut scene = Scene::new();
        mount(&mut scene, root, SIDE, SIDE, 1.0);
        check(&scene, &pieces, "mounting");
        for _ in 0..12 {
            let what = change(&mut pieces, &mut random, &mut last_id);
            pile.set(pieces.clone());
            flush::flush(&mut scene, SIDE, SIDE, 1.0);
            check(&scene, &pieces, what);
        }
    }
}
