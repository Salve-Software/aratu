//! Where the way of a layer leaps: from one step to the next it is somewhere else, or it comes or goes. A
//! track that passed between the two would show it half way, where it never was.

use aratu_scene::Placement;

const SEEN_FADE: f32 = 0.15;
const SEEN_MOVE: f32 = 6.0;
const HALF: f32 = 0.5;
const AWAY_FROM_THE_CORNER: f32 = 64.0;
const TIMES_THE_STEPS_AROUND: f32 = 4.0;

#[derive(Clone, Copy, Default)]
struct Step {
    fade: f32,
    way: f32,
}

impl Step {
    fn between(from: &Placement, to: &Placement) -> Self {
        let way = [0.0, AWAY_FROM_THE_CORNER].map(|inside| {
            let place = |of: &Placement| of.transform.apply(of.offset.map(|side| side + inside));
            let (from, to) = (place(from), place(to));
            (to[0] - from[0]).abs().max((to[1] - from[1]).abs())
        });
        Self {
            fade: (to.opacity - from.opacity).abs(),
            way: way[0].max(way[1]),
        }
    }

    fn leaps_beside(self, before: Self, after: Self) -> bool {
        let is_sudden =
            |own: f32, before: f32, after: f32| own > TIMES_THE_STEPS_AROUND * before.max(after);
        self.fade >= HALF
            || (self.fade > SEEN_FADE && is_sudden(self.fade, before.fade, after.fade))
            || (self.way > SEEN_MOVE && is_sudden(self.way, before.way, after.way))
    }
}

pub(super) fn cuts_in(places: &[Placement]) -> Vec<u32> {
    let steps = places.windows(2);
    let steps: Vec<Step> = steps
        .map(|pair| Step::between(&pair[0], &pair[1]))
        .collect();
    let step = |at: Option<usize>| at.and_then(|at| steps.get(at)).copied().unwrap_or_default();
    let leaps = |at: &usize| {
        let (before, after) = (step(at.checked_sub(1)), step(Some(at + 1)));
        steps[*at].leaps_beside(before, after)
    };
    (0..steps.len()).filter(leaps).map(|at| at as u32).collect()
}

// Where a layer that shows is gone at once and stays so, as a screen that another one covers. What moves
// beside it may go on for longer.
pub(super) fn last_cut(places: &[Placement]) -> Option<u32> {
    if places.last()?.opacity > 0.0 {
        return None;
    }
    let shown = places.iter().rposition(|place| place.opacity > 0.0)?;
    let step = |from: usize| Step::between(&places[from], &places[from + 1]);
    let before = shown.checked_sub(1).map(step).unwrap_or_default();
    let is_at_once = step(shown).leaps_beside(before, Step::default());
    is_at_once.then_some(shown as u32)
}

#[cfg(test)]
mod tests {
    use aratu_scene::Transform;

    use super::*;

    fn at(x: f32, opacity: f32) -> Placement {
        Placement {
            offset: [x, 0.0],
            opacity,
            ..Placement::default()
        }
    }

    #[test]
    fn what_is_somewhere_else_at_once_leaps_and_what_goes_fast_does_not() {
        let held = [0.0, 0.0, 0.0, 50.0, 50.0, 52.0, 54.0];
        assert_eq!(cuts_in(&held.map(|x| at(x, 1.0))), [2]);
        let thrown = [0.0, 40.0, 75.0, 100.0, 118.0, 130.0];
        assert!(cuts_in(&thrown.map(|x| at(x, 1.0))).is_empty());
        let small = [0.0, 0.0, 3.0, 3.0];
        assert!(cuts_in(&small.map(|x| at(x, 1.0))).is_empty());
    }

    #[test]
    fn what_comes_at_once_leaps_and_what_fades_in_does_not() {
        let drawn_frame_by_frame = [0.0, 1.0, 1.0, 0.0, 0.0, 1.0];
        assert_eq!(
            cuts_in(&drawn_frame_by_frame.map(|part| at(0.0, part))),
            [0, 2, 4]
        );
        let fading = [0.0, 0.25, 0.5, 0.75, 1.0];
        assert!(cuts_in(&fading.map(|part| at(0.0, part))).is_empty());
        assert_eq!(
            cuts_in(&[0.2, 0.2, 0.6, 0.6].map(|part| at(0.0, part))),
            [1]
        );
    }

    #[test]
    fn what_is_gone_at_once_leaps_there_and_what_fades_out_does_not() {
        let last_cut_of = |parts: &[f32]| {
            let places: Vec<_> = parts.iter().map(|part| at(0.0, *part)).collect();
            last_cut(&places)
        };
        assert_eq!(last_cut_of(&[1.0, 1.0, 1.0, 0.0]), Some(2));
        assert_eq!(last_cut_of(&[1.0, 1.0, 0.0, 0.0, 0.0]), Some(1));
        assert_eq!(last_cut_of(&[0.4, 0.4, 0.0, 0.0]), Some(1));
        assert_eq!(last_cut_of(&[0.6, 0.0]), Some(0));
        for other in [&[0.0][..], &[1.0, 0.5, 0.25, 0.0], &[0.0, 1.0, 1.0]] {
            assert_eq!(last_cut_of(other), None, "{other:?}");
        }
    }

    #[test]
    fn what_is_turned_at_once_leaps() {
        let turned = |radians: f32| Placement {
            transform: Transform::around([0.0; 2], 1.0, radians),
            ..Placement::default()
        };
        assert_eq!(cuts_in(&[0.0, 0.0, 1.5, 1.5].map(turned)), [1]);
        assert!(cuts_in(&[0.0, 0.1, 0.2, 0.3].map(turned)).is_empty());
    }
}
