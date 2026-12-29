//! Trims outlines and rounds their corners.

use crate::bezier::{Bezier, Corner, Segment, distance, mix};

const ROUND: f32 = 0.5519;
const UNSEEN: f32 = 1e-5;

pub(crate) fn parts_left([start, end]: [f32; 2], offset: f32) -> Vec<[f32; 2]> {
    let [start, end] = [start, end].map(|at| at.clamp(0.0, 1.0));
    let (from, length) = (start.min(end), (start - end).abs());
    if length >= 1.0 - UNSEEN {
        return vec![[0.0, 1.0]];
    }
    if length <= UNSEEN {
        return Vec::new();
    }
    let from = (from + offset).rem_euclid(1.0);
    let to = from + length;
    if to <= 1.0 + UNSEEN {
        vec![[from, to.min(1.0)]]
    } else {
        vec![[from, 1.0], [0.0, to - 1.0]]
    }
}

pub(crate) fn cut(outline: &Bezier, parts: &[[f32; 2]]) -> Vec<Bezier> {
    let measured: Vec<(Segment, f32)> = outline
        .segments()
        .map(|segment| (segment, segment.length()))
        .collect();
    let mut left: Vec<Bezier> = Vec::new();
    for [from, to] in parts {
        let mut along = 0.0;
        let mut part = Bezier::default();
        for (segment, length) in &measured {
            let (start, end) = (from - along, to - along);
            along += length;
            if start >= *length || end <= 0.0 || *length <= 0.0 {
                continue;
            }
            let first = if start > 0.0 {
                segment.part_at(start)
            } else {
                0.0
            };
            let last = if end < *length {
                segment.part_at(end)
            } else {
                1.0
            };
            if first < last {
                part.go_on(segment.between(first, last));
            }
        }
        let goes_on = outline.is_closed && *from <= 0.0 && !left.is_empty();
        match left.last_mut().filter(|_| goes_on) {
            Some(before) => {
                for segment in part.segments().collect::<Vec<_>>() {
                    before.go_on(segment);
                }
            }
            None if !part.corners.is_empty() => left.push(part),
            None => {}
        }
    }
    left
}

pub(crate) fn length_of(outline: &Bezier) -> f32 {
    outline.segments().map(|segment| segment.length()).sum()
}

// After Effects rounds only the corners between two straight lines.
pub(crate) fn round(outline: &Bezier, radius: f32) -> Bezier {
    let count = outline.corners.len();
    if radius <= 0.0 || count < 2 {
        return outline.clone();
    }
    let mut corners = Vec::with_capacity(2 * count);
    for (at, corner) in outline.corners.iter().enumerate() {
        let is_end = !outline.is_closed && (at == 0 || at == count - 1);
        if is_end || !corner.is_sharp() {
            corners.push(*corner);
            continue;
        }
        let toward = |other: usize| {
            let other = outline.corners[other % count].at;
            let far = distance(corner.at, other);
            let part = if far > 0.0 {
                radius.min(far / 2.0) / far
            } else {
                0.0
            };
            let place = mix(corner.at, other, part);
            (place, mix(place, corner.at, ROUND))
        };
        let ((before, out), (after, into)) = (toward(at + count - 1), toward(at + 1));
        corners.push(Corner {
            at: before,
            before,
            after: out,
        });
        corners.push(Corner {
            at: after,
            before: into,
            after,
        });
    }
    Bezier {
        corners,
        is_closed: outline.is_closed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square() -> Bezier {
        let corners = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
        Bezier {
            corners: corners.map(Corner::sharp).into(),
            is_closed: true,
        }
    }

    #[test]
    fn a_trim_leaves_what_is_between_its_ends_wherever_it_begins() {
        assert_eq!(parts_left([0.0, 1.0], 0.3), [[0.0, 1.0]]);
        assert!(parts_left([0.4, 0.4], 0.0).is_empty());
        assert_eq!(
            parts_left([0.75, 0.25], 0.0),
            [[0.25, 0.75]],
            "in any order"
        );
        assert_eq!(parts_left([0.0, 0.5], 0.75), [[0.75, 1.0], [0.0, 0.25]]);
        assert_eq!(parts_left([0.0, 0.5], -3.0), [[0.0, 0.5]]);
    }

    #[test]
    fn a_cut_goes_around_corners_and_over_the_start() {
        let side = cut(&square(), &[[5.0, 15.0]]);
        let places: Vec<_> = side[0].corners.iter().map(|corner| corner.at).collect();
        assert_eq!(places, [[5.0, 0.0], [10.0, 0.0], [10.0, 5.0]]);
        let over = cut(&square(), &[[35.0, 40.0], [0.0, 5.0]]);
        assert_eq!(over.len(), 1, "one line without an end at the start");
        let places: Vec<_> = over[0].corners.iter().map(|corner| corner.at).collect();
        assert_eq!(places, [[0.0, 5.0], [0.0, 0.0], [5.0, 0.0]]);
    }

    #[test]
    fn a_round_corner_begins_so_far_before_it_and_no_farther_than_half_way() {
        let round = |radius: f32| {
            let outline = super::round(&square(), radius);
            outline
                .corners
                .iter()
                .map(|corner| corner.at)
                .collect::<Vec<_>>()
        };
        assert_eq!(round(2.0)[..2], [[0.0, 2.0], [2.0, 0.0]]);
        assert_eq!(round(50.0)[..2], [[0.0, 5.0], [5.0, 0.0]]);
        let open = Bezier {
            is_closed: false,
            ..square()
        };
        assert_eq!(super::round(&open, 2.0).corners.len(), 6, "its ends stay");
    }
}
