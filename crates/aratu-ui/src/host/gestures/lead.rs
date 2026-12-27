//! Where a finger will be as a frame is seen: along the curve that fits the last places it was at.

const REMEMBERED: usize = 12;
const SECONDS_OF_THE_CURVE: f64 = 0.045;
const FARTHEST_SECONDS: f64 = 0.020;
// All of it goes past the corners of handwriting too often.
const PART_OF_THE_WAY: f64 = 0.85;
const LATE_PLACES_AWAITED: f64 = 1.2;

#[derive(Clone, Copy, Default)]
struct Place {
    at: [f32; 2],
    time: f64,
}

#[derive(Default)]
pub(super) struct Lead {
    last: [Place; REMEMBERED],
    count: usize,
    told: Option<[f32; 2]>,
    has_new: bool,
    rests_at: f64,
}

impl Lead {
    pub(super) fn add(&mut self, at: [f32; 2], time: f64) {
        self.last[self.count % REMEMBERED] = Place { at, time };
        self.count += 1;
        (self.told, self.has_new) = (None, true);
    }

    pub(super) fn set_seen(&mut self, seen: f64) {
        self.told = self.place_at(seen);
        self.rests_at = seen + LATE_PLACES_AWAITED * self.seconds_between_places();
    }

    pub(super) fn changes_as_a_frame_begins(&mut self, seen: Option<f64>) -> bool {
        let (has_new, before) = (std::mem::take(&mut self.has_new), self.told);
        match seen {
            Some(seen) if has_new && before.is_none() => self.set_seen(seen),
            _ if has_new => {}
            Some(seen) if seen < self.rests_at => self.told = self.place_at(seen),
            _ => self.told = None,
        }
        self.told != before
    }

    pub(super) fn is_ahead_or_new(&self) -> bool {
        self.has_new || self.told.is_some()
    }

    pub(super) fn told(&self) -> Option<[f32; 2]> {
        self.told
    }

    pub(super) fn moved_at(&self) -> f64 {
        self.newest_first().next().unwrap_or_default().time
    }

    fn newest_first(&self) -> impl Iterator<Item = Place> {
        let known = self.count.min(REMEMBERED);
        (1..=known).map(|back| self.last[(self.count - back) % REMEMBERED])
    }

    fn places_of_the_curve(&self) -> impl Iterator<Item = Place> {
        let from = self.moved_at() - SECONDS_OF_THE_CURVE;
        self.newest_first()
            .take_while(move |place| place.time >= from)
    }

    fn seconds_between_places(&self) -> f64 {
        let oldest = self.places_of_the_curve().last().unwrap_or_default().time;
        let steps = self.places_of_the_curve().count().max(2) - 1;
        (self.moved_at() - oldest) / steps as f64
    }

    fn place_at(&self, seen: f64) -> Option<[f32; 2]> {
        let mut places = self.places_of_the_curve();
        let newest = places.next()?;
        let mut sums = Sums::default();
        for place in places {
            let way = [0, 1].map(|side| f64::from(place.at[side] - newest.at[side]));
            sums.add(place.time - newest.time, way);
        }
        let ahead = (seen - newest.time).clamp(0.0, FARTHEST_SECONDS);
        let gone = sums.way_after(ahead * PART_OF_THE_WAY);
        let there = [0, 1].map(|side| newest.at[side] + gone[side] as f32);
        (there != newest.at).then_some(there)
    }
}

// Those of a least squares fit of `speed * time + bend * time²`, which is nothing at the newest place.
#[derive(Default)]
struct Sums {
    squares: f64,
    cubes: f64,
    fourths: f64,
    by_time: [f64; 2],
    by_square: [f64; 2],
}

impl Sums {
    fn add(&mut self, time: f64, way: [f64; 2]) {
        let square = time * time;
        self.squares += square;
        self.cubes += square * time;
        self.fourths += square * square;
        let sums = self.by_time.iter_mut().zip(&mut self.by_square);
        for ((by_time, by_square), way) in sums.zip(way) {
            *by_time += time * way;
            *by_square += square * way;
        }
    }

    fn way_after(&self, seconds: f64) -> [f64; 2] {
        if self.squares <= 0.0 {
            return [0.0; 2];
        }
        let determinant = self.squares * self.fourths - self.cubes * self.cubes;
        let is_curve = determinant > 1e-6 * self.squares * self.fourths;
        [0, 1].map(|side| {
            let (by_time, by_square) = (self.by_time[side], self.by_square[side]);
            if !is_curve {
                return by_time / self.squares * seconds;
            }
            let speed = (by_time * self.fourths - by_square * self.cubes) / determinant;
            let bend = (self.squares * by_square - self.cubes * by_time) / determinant;
            speed * seconds + bend * seconds * seconds
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lead(rate: f64, count: u32, place: impl Fn(f64) -> [f64; 2]) -> (Lead, f64) {
        let mut lead = Lead::default();
        let mut time = 0.0;
        for at in 0..count {
            time = f64::from(at) / rate;
            lead.add(place(time).map(|side| side as f32), time);
        }
        (lead, time)
    }

    fn distance(one: [f32; 2], other: [f64; 2]) -> f64 {
        (f64::from(one[0]) - other[0]).hypot(f64::from(one[1]) - other[1])
    }

    #[test]
    fn a_finger_that_goes_evenly_is_told_most_of_its_way_ahead() {
        let place = |time: f64| [100.0 + 600.0 * time, 40.0 - 300.0 * time];
        for rate in [60.0, 120.0, 240.0] {
            let (lead, last) = lead(rate, 9, place);
            for (ahead, told) in [(0.004, 0.004), (0.012, 0.012), (0.035, FARTHEST_SECONDS)] {
                let there = lead.place_at(last + ahead).expect("a place");
                let off = distance(there, place(last + PART_OF_THE_WAY * told));
                assert!(off < 0.01, "{off} at {rate} Hz, {ahead} s ahead");
            }
        }
    }

    #[test]
    fn a_finger_that_writes_is_told_nearer_to_where_it_will_be() {
        let place = |time: f64| {
            let turn = 14.0 * time;
            [
                40.0 * time * 8.0 + 22.0 * turn.sin(),
                26.0 * (1.7 * turn).cos(),
            ]
        };
        for rate in [60.0, 120.0, 240.0] {
            let (mut behind, mut off) = (0.0, 0.0);
            for count in 8..150 {
                let (lead, last) = lead(rate, count, place);
                let seen = last + 0.014;
                let told = lead.place_at(seen).expect("a place");
                off += distance(told, place(seen));
                behind += distance(place(last).map(|side| side as f32), place(seen));
            }
            assert!(off < 0.3 * behind, "{off} and {behind} at {rate} Hz");
        }
    }

    #[test]
    fn a_finger_that_has_just_come_is_where_it_is() {
        let mut lead = Lead::default();
        assert_eq!(lead.place_at(1.0), None);
        lead.add([5.0, 6.0], 1.0);
        assert_eq!(lead.place_at(1.010), None);
        lead.add([7.0, 6.0], 1.0);
        assert_eq!(lead.place_at(1.010), None, "two at one time");
        lead.add([9.0, 6.0], 1.010);
        let [x, _] = lead.place_at(1.020).expect("a place");
        assert!((9.5..13.0).contains(&x), "{x}");
        assert_eq!(lead.place_at(1.009), None, "that was before");
    }

    fn refreshes_that_go_on_without_a_place(rate: f64) -> usize {
        let (mut lead, last) = lead(rate, 7, |time| [600.0 * time, 0.0]);
        lead.set_seen(last + 0.014);
        assert!(!lead.changes_as_a_frame_begins(None), "one came for it");
        let refreshes = (1..).map(|frame| last + 0.014 + f64::from(frame) / 120.0);
        let goes_on = |seen: &f64| {
            lead.changes_as_a_frame_begins(Some(*seen));
            lead.told().is_some()
        };
        refreshes.take_while(goes_on).count()
    }

    #[test]
    fn a_frame_with_no_new_place_goes_on_only_as_long_as_one_may_be_late() {
        assert_eq!(
            [60.0, 120.0, 240.0].map(refreshes_that_go_on_without_a_place),
            [2, 1, 0]
        );
    }

    #[test]
    fn when_a_frame_is_seen_may_be_known_only_as_it_begins() {
        let (mut lead, last) = lead(120.0, 7, |time| [600.0 * time, 0.0]);
        assert_eq!(lead.told(), None);
        assert!(lead.is_ahead_or_new() && lead.changes_as_a_frame_begins(Some(last + 0.010)));
        let [x, _] = lead.told().expect("a place ahead");
        assert!((x - 600.0 * (last as f32 + 0.0085)).abs() < 0.01, "{x}");
        assert!(lead.changes_as_a_frame_begins(None) && !lead.is_ahead_or_new());
    }

    #[test]
    fn only_the_last_places_count() {
        let mut lead = Lead::default();
        for at in 0..40 {
            let time = f64::from(at) / 240.0;
            let x = if at < 20 { -8.0 } else { 2.0 } * (at - 20) as f32;
            lead.add([x, 0.0], time);
        }
        let [x, _] = lead.place_at(39.0 / 240.0 + 0.010).expect("a place");
        assert!((x - (38.0 + 480.0 * 0.0085)).abs() < 0.01, "{x}");
    }
}
