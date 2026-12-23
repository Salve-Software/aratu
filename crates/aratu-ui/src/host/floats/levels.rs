//! How high each float is piled, to cover the ones before it.

use aratu_scene::Rect;

use crate::element::content::Paints;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Floating {
    InLayer(Paints),
    InPane { moves: bool },
}

impl Floating {
    fn needs_level_over(self, below: Self) -> bool {
        match (below, self) {
            (_, Self::InPane { .. }) => false,
            (Self::InPane { .. }, Self::InLayer(_)) => true,
            (Self::InLayer(below), Self::InLayer(above)) => !matches!(
                (below, above),
                (Paints::Nothing, _) | (_, Paints::Nothing) | (Paints::Boxes, Paints::Letters)
            ),
        }
    }

    fn moves(self) -> bool {
        self == Self::InPane { moves: true }
    }
}

pub(super) fn overlapping(areas: &mut [(Rect, usize)]) -> Vec<[usize; 2]> {
    areas.sort_unstable_by(|(one, _), (other, _)| one.y.total_cmp(&other.y));
    let mut pairs = Vec::new();
    let mut open: Vec<(Rect, usize)> = Vec::new();
    for &(area, float) in &*areas {
        open.retain(|(above, _)| above.y + above.h > area.y);
        let beside =
            |(other, _): &&(Rect, usize)| other.x < area.x + area.w && area.x < other.x + other.w;
        pairs.extend(open.iter().filter(beside).map(|(_, other)| [*other, float]));
        open.push((area, float));
    }
    pairs
}

pub(super) fn levels(floats: &[Floating], mut pairs: Vec<[usize; 2]>) -> Vec<usize> {
    for pair in &mut pairs {
        pair.sort_unstable();
    }
    pairs.sort_unstable_by_key(|[_, above]| *above);
    let mut pairs = pairs.into_iter().peekable();
    let mut levels = Vec::with_capacity(floats.len());
    let (mut highest, mut highest_moving) = (0, None);
    for (at, float) in floats.iter().enumerate() {
        let mut level = match (float, highest_moving) {
            (Floating::InPane { moves: true }, _) => highest,
            (Floating::InPane { moves: false }, Some(moving)) => moving,
            (Floating::InLayer(_), Some(moving)) => moving + 1,
            (_, None) => 0,
        };
        while let Some([below, _]) = pairs.next_if(|[_, above]| *above == at) {
            let step = usize::from(float.needs_level_over(floats[below]));
            level = level.max(levels[below] + step);
        }
        if float.moves() {
            highest_moving = Some(level);
        }
        highest = highest.max(level);
        levels.push(level);
    }
    levels
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOX: Floating = Floating::InLayer(Paints::Boxes);
    const WORDS: Floating = Floating::InLayer(Paints::Letters);
    const CARD: Floating = Floating::InLayer(Paints::Mixed);
    const PANE: Floating = Floating::InPane { moves: false };
    const MOVING: Floating = Floating::InPane { moves: true };

    fn piled(floats: &[Floating]) -> Vec<usize> {
        let above = |at| (0..at).map(move |below| [at, below]);
        levels(floats, (0..floats.len()).flat_map(above).collect())
    }

    #[test]
    fn floats_apart_share_the_lowest_level() {
        assert_eq!(levels(&[CARD, BOX, PANE, WORDS], Vec::new()), [0; 4]);
        assert_eq!(levels(&[CARD, CARD, CARD], vec![[2, 0]]), [0, 0, 1]);
    }

    #[test]
    fn a_float_goes_up_only_when_its_layer_would_paint_it_under() {
        assert_eq!(piled(&[CARD, CARD, CARD]), [0, 1, 2]);
        assert_eq!(piled(&[BOX, WORDS]), [0, 0], "letters are over boxes");
        assert_eq!(piled(&[WORDS, BOX]), [0, 1]);
        assert_eq!(piled(&[CARD, PANE, PANE]), [0, 0, 0], "panes have layers");
        assert_eq!(piled(&[PANE, CARD, PANE]), [0, 1, 1]);
        assert_eq!(piled(&[CARD, Floating::InLayer(Paints::Nothing)]), [0, 0]);
    }

    #[test]
    fn what_moves_may_be_over_or_under_any_other() {
        let apart = |floats: &[Floating]| levels(floats, Vec::new());
        assert_eq!(apart(&[CARD, MOVING, CARD, CARD]), [0, 0, 1, 1]);
        assert_eq!(apart(&[MOVING, MOVING, PANE, MOVING]), [0; 4]);
        assert_eq!(apart(&[MOVING, CARD, MOVING, CARD]), [0, 1, 1, 2]);
    }

    #[test]
    fn areas_that_overlap_are_found_whatever_their_order() {
        let side = 10.0;
        let grid = |at: u8| {
            let [x, y] = [at % 8, at / 8].map(|at| f32::from(at) * side);
            (Rect::new(x, y, side, side), usize::from(at))
        };
        let mut areas: Vec<_> = (0..64).rev().map(grid).collect();
        assert!(overlapping(&mut areas).is_empty(), "side by side");

        areas.push((Rect::new(5.0, 5.0, side, side), 64));
        let mut found: Vec<_> = overlapping(&mut areas).into_iter().flatten().collect();
        found.retain(|float| *float != 64);
        found.sort_unstable();
        assert_eq!(found, [0, 1, 8, 9]);
    }
}
