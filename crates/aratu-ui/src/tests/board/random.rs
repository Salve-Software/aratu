//! Cards that are held at random while the app changes its lists at random. In each frame a card is
//! seen once at most, and the one that is held is under the finger.

use super::*;
use crate::host::memory::nodes_in_use;
use crate::tests::seeds;

const STEPS: u32 = 60;

struct Random(u32);

impl Random {
    fn below(&mut self, limit: u32) -> u32 {
        self.0 = self.0.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (self.0 >> 16) % limit
    }

    fn point(&mut self) -> [f32; 2] {
        [self.below(300) as f32, 40.0 + self.below(340) as f32]
    }
}

struct InHand {
    id: u32,
    apart: [f32; 2],
}

struct Player {
    kanban: Kanban,
    random: Random,
    finger: Option<[f32; 2]>,
    in_hand: Option<InHand>,
    next: u32,
    gone_since: u32,
}

fn refuse(_: [Cards; 3], _: Slot<usize>, _: Slot<usize>) {}

fn put_in_order(columns: [Cards; 3], from: Slot<usize>, to: Slot<usize>) {
    put(columns, from, to);
    columns[to.list].update(|cards| cards.sort_unstable());
}

fn put_later_or_at_the_end(columns: [Cards; 3], from: Slot<usize>, to: Slot<usize>) {
    let mut card = None;
    columns[from.list].update(|cards| card = Some(cards.remove(from.index)));
    let card = card.expect("a card");
    after(Duration::from_millis(30), move || {
        columns[to.list].update(|cards| cards.insert(to.index.min(cards.len()), card));
    });
}

impl Player {
    fn new(seed: u32) -> Self {
        let puts: [Put; 4] = [put, put_later_or_at_the_end, put_in_order, refuse];
        let kanban = Kanban::of(Plan {
            put: puts[seed as usize % 4],
            cards: [(0..12).collect(), (20..23).collect(), Vec::new()],
            ..Plan::default()
        });
        Self {
            kanban,
            random: Random(seed),
            finger: None,
            in_hand: None,
            next: 100,
            gone_since: 0,
        }
    }

    fn step(&mut self) -> &'static str {
        match self.random.below(12) {
            0..3 if self.finger.is_none() => {
                self.press();
                "a finger holds"
            }
            0..6 => {
                self.go();
                "the finger goes"
            }
            6 => {
                self.lift();
                "the finger lifts"
            }
            7..9 => {
                self.change();
                "the app changes its lists"
            }
            _ => {
                for _ in 0..=self.random.below(30) {
                    self.frame();
                }
                "time goes on"
            }
        }
    }

    // Rows may still make room as it goes down, so what it holds is looked at once it does.
    fn press(&mut self) {
        let at = self.random.point();
        self.finger = Some(at);
        self.kanban.app.press(at);
        for _ in 0..70 {
            self.frame();
        }
        if self.kanban.board.held_over().is_none() {
            return;
        }
        let ids = self.kanban.cards().concat();
        self.in_hand = ids.iter().find_map(|id| {
            let place = *self.kanban.places_of(*id).first()?;
            let apart = [place.x - at[0], place.y - at[1]];
            let is_under =
                apart[0] > -COLUMN && apart[0] <= 3.0 && apart[1] > -CARD && apart[1] <= 3.0;
            let is_lifted = self.kanban.scale_of(*id) > 1.02;
            (is_under && is_lifted).then_some(InHand { id: *id, apart })
        });
    }

    fn go(&mut self) {
        let (Some(from), to) = (self.finger, self.random.point()) else {
            return self.frame();
        };
        let steps = 1 + self.random.below(20);
        for step in 1..=steps {
            let part = step as f32 / steps as f32;
            let at = [0, 1].map(|side| from[side] + (to[side] - from[side]) * part);
            gestures::finger_move(FINGER, at, self.kanban.clock);
            self.finger = Some(at);
            self.frame();
        }
    }

    fn lift(&mut self) {
        if let Some(at) = self.finger.take() {
            self.kanban.lift(at);
            self.in_hand = None;
        }
        self.frame();
    }

    fn change(&mut self) {
        let list = self.random.below(3) as usize;
        let cards = self.kanban.columns[list];
        let count = cards.with(Vec::len) as u32;
        let at = self.random.below(count + 1) as usize;
        match self.random.below(4) {
            0 | 1 => {
                self.next += 1;
                let new = self.next;
                cards.update(|cards| cards.insert(at, new));
            }
            2 if count > 0 => cards.update(|cards| {
                cards.remove(at.min(cards.len() - 1));
            }),
            _ if count > 0 => {
                let to = slot((list + 1) % 3, 0);
                put(
                    self.kanban.columns,
                    slot(list, at.min(count as usize - 1)),
                    to,
                );
            }
            _ => {}
        }
        self.frame();
    }

    fn frame(&mut self) {
        self.kanban.advance(FRAME);
        let ids = self.kanban.cards().concat();
        for id in &ids {
            let places = self.kanban.places_of(*id);
            assert!(places.len() <= 1, "card {id} is seen twice: {places:?}");
        }
        let Some((InHand { id, apart }, at)) = self.in_hand.as_ref().zip(self.finger) else {
            return;
        };
        if !ids.contains(id) {
            self.gone_since += 1;
            if self.gone_since > 40 {
                self.in_hand = None;
            }
            return;
        }
        if std::mem::take(&mut self.gone_since) > 25 {
            self.in_hand = None;
            return;
        }
        let places = self.kanban.places_of(*id);
        let place = places
            .first()
            .unwrap_or_else(|| panic!("card {id} is not seen"));
        let off = [place.x - at[0] - apart[0], place.y - at[1] - apart[1]];
        assert!(
            off.iter().all(|off| off.abs() < 2.5),
            "card {id} is off by {off:?}"
        );
    }

    fn end(&mut self) {
        self.lift();
        self.kanban.advance(0.5);
        self.kanban.app.settle();
        assert_eq!(self.kanban.board.held_over(), None);
        for position in self.kanban.positions {
            position.set(0.0);
        }
        self.kanban.app.settle();
        let in_sight =
            |id: &u32, [_, y]: [f32; 2]| y < 390.0 && self.kanban.places_of(*id).len() == 1;
        for (list, cards) in self.kanban.cards().into_iter().enumerate() {
            for (index, id) in cards.iter().enumerate() {
                let corner = corner_at(list, index);
                if corner[1] < 390.0 {
                    assert!(in_sight(id, corner), "card {id} is not seen");
                    assert_eq!(self.kanban.corner_of(*id), corner, "card {id}");
                }
            }
        }
    }
}

#[test]
fn cards_are_seen_once_whatever_happens() {
    for seed in seeds(40) {
        let mut player = Player::new(seed);
        let mut story = Vec::new();
        for _ in 0..STEPS {
            let is_told = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| player.step()));
            match is_told {
                Ok(told) => story.push(told),
                Err(problem) => {
                    eprintln!("seed {seed}, after {story:?}");
                    std::panic::resume_unwind(problem);
                }
            }
        }
        player.end();
    }
}

#[test]
fn nothing_stays_behind_of_what_was_held() {
    let mut kanban = Kanban::new();
    let round = |kanban: &mut Kanban| {
        kanban.app.drag_held(middle_of(0, 0), middle_of(2, 0), 0.3);
        kanban.app.settle();
        kanban.app.drag_held(middle_of(2, 0), middle_of(0, 0), 0.3);
        kanban.app.settle();
    };
    round(&mut kanban);
    let before = nodes_in_use();
    for _ in 0..10 {
        round(&mut kanban);
    }
    assert_eq!(nodes_in_use(), before);
}
