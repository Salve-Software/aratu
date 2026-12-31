//! What an app keeps of its updates from one start to the next.

const MOST_TRIES: u32 = 2;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct State {
    pub(crate) installed: Option<u32>,
    pub(crate) broke: Vec<u32>,
    pub(crate) list_made: u64,
    pub(crate) is_early: bool,
    tries: u32,
    place: Option<u32>,
}

impl State {
    pub(crate) fn begin(&mut self, counts: bool) -> Option<u32> {
        let number = self.installed?;
        if self.tries >= MOST_TRIES {
            self.give_up(number);
            return None;
        }
        self.tries += u32::from(counts);
        Some(number)
    }

    pub(crate) fn count(&mut self, number: u32) {
        self.try_again(number, |tries| tries + 1);
    }

    pub(crate) fn take_back(&mut self, number: u32) {
        self.try_again(number, |tries| tries.saturating_sub(1));
    }

    pub(crate) fn went_well(&mut self, number: u32) {
        self.try_again(number, |_| 0);
    }

    // The app may have another one by now, which says nothing of itself yet.
    fn try_again(&mut self, number: u32, tries: impl FnOnce(u32) -> u32) {
        if self.installed == Some(number) {
            self.tries = tries(self.tries);
        }
    }

    pub(crate) fn give_up(&mut self, number: u32) {
        self.forget(number);
        if !self.broke.contains(&number) {
            self.broke.push(number);
        }
    }

    pub(crate) fn forget(&mut self, number: u32) {
        if self.installed == Some(number) {
            self.install(None);
        }
    }

    pub(crate) fn install(&mut self, number: Option<u32>) {
        self.installed = number;
        self.tries = 0;
    }

    // A part of the apps gets an update first: those with the first places of a hundred.
    pub(crate) fn place(&mut self, any: impl FnOnce() -> u64) -> u32 {
        *self.place.get_or_insert_with(|| (any() % 100) as u32)
    }
}

impl State {
    pub(crate) fn to_text(&self) -> String {
        let of_one = |name, number: &Option<u32>| number.map(|number| (name, u64::from(number)));
        let broke = self.broke.iter().map(|number| ("broke", (*number).into()));
        let mut all: Vec<(&str, u64)> = broke.collect();
        all.extend(of_one("installed", &self.installed));
        all.extend(of_one("place", &self.place));
        all.extend([
            ("tries", self.tries.into()),
            ("early", self.is_early.into()),
            ("list", self.list_made),
        ]);
        let line = |(name, number): &(&str, u64)| format!("{name} {number}\n");
        all.iter().map(line).collect()
    }

    pub(crate) fn from_text(text: &str) -> Self {
        let mut state = Self::default();
        for (name, number) in text.lines().filter_map(|line| line.split_once(' ')) {
            let Ok(number) = number.parse::<u64>() else {
                continue;
            };
            let small = number as u32;
            match name {
                "installed" => state.installed = Some(small),
                "place" => state.place = Some(small),
                "broke" => state.broke.push(small),
                "tries" => state.tries = small,
                "early" => state.is_early = number == 1,
                "list" => state.list_made = number,
                _ => {}
            }
        }
        state
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(number: u32) -> State {
        let mut state = State::default();
        state.install(Some(number));
        state
    }

    #[test]
    fn an_update_that_breaks_two_starts_is_never_tried_again() {
        let mut state = with(3);
        assert_eq!([state.begin(true), state.begin(true)], [Some(3), Some(3)]);
        assert_eq!(state.begin(true), None);
        assert_eq!((state.installed, &*state.broke), (None, &[3][..]));
        assert_eq!(state.begin(true), None);
        state.install(Some(4));
        assert_eq!(state.begin(true), Some(4), "the next one is tried");
    }

    #[test]
    fn a_start_that_went_well_forgets_those_before() {
        let mut state = with(3);
        for _ in 0..5 {
            assert_eq!(state.begin(true), Some(3));
            state.went_well(3);
        }
    }

    #[test]
    fn a_start_that_says_nothing_leaves_those_before_as_they_were() {
        let mut state = with(3);
        assert_eq!(state.begin(true), Some(3), "it broke");
        for _ in 0..5 {
            assert_eq!(state.begin(true), Some(3), "nobody saw it");
            state.take_back(3);
            assert_eq!(state.begin(false), Some(3), "the system only got ready");
        }
        assert_eq!(state.begin(true), Some(3), "it broke again");
        assert_eq!(state.begin(true), None);
    }

    #[test]
    fn what_becomes_of_the_one_that_runs_is_not_said_of_the_next_one() {
        let mut state = with(3);
        assert_eq!(state.begin(true), Some(3));
        state.install(Some(4));
        state.count(3);
        state.give_up(3);
        assert_eq!((state.installed, state.tries), (Some(4), 0));
        assert_eq!(state.broke, [3]);
    }

    #[test]
    fn it_is_the_same_at_the_next_start() {
        let mut state = with(4);
        state.broke = vec![1, 3];
        state.list_made = 1_767_190_000;
        state.is_early = true;
        assert_eq!(state.place(|| 1_234), 34);
        assert_eq!(state.begin(true), Some(4));
        let mut next = State::from_text(&state.to_text());
        assert_eq!(next, state);
        assert_eq!(next.place(|| 99), 34, "an app stays where it is");
        assert_eq!(
            State::from_text("installed x\nfrom later 7\n\0"),
            State::default()
        );
    }
}
