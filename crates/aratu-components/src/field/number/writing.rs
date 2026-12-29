//! What is written in the field of a number, beside the number that counts.

use aratu_ui::{Keyboard, Memo, Phrase, Signal, effect, localized, memo, signal, untrack};

use super::range::{Ends, Judged};
use super::reading::{Reading, read};
use super::{FieldNumber, Read};
use crate::stepper::number::Number;

pub(super) type ProblemIn<V> = Box<dyn Fn(V) -> Option<String>>;

// What the field shows by itself, and the number that this is for. It counts again while something else
// that is written there is none.
#[derive(Clone, PartialEq)]
struct Shown<V> {
    text: String,
    value: V,
}

#[derive(Clone)]
pub(super) struct Writing<V: FieldNumber> {
    text: Signal<String>,
    value: Signal<V>,
    shown: Signal<Shown<V>>,
    last_seen: Signal<V>,
    pub(super) is_told: Signal<bool>,
    ends: Read<Ends<V::Number>>,
    decimals: Option<u8>,
}

impl<V: FieldNumber> Writing<V> {
    pub(super) fn new(
        text: Signal<String>,
        value: Signal<V>,
        ends: Read<Ends<V::Number>>,
        decimals: Option<u8>,
    ) -> Self {
        let now = value.get_untracked();
        let shown = signal(Shown {
            text: String::new(),
            value: now,
        });
        let writing = Self {
            text,
            value,
            shown,
            last_seen: signal(now),
            is_told: signal(false),
            ends,
            decimals,
        };
        writing.show(now);
        writing.follow_both_ways();
        writing
    }

    pub(super) fn keyboard(&self) -> Keyboard {
        let has_minus = untrack(|| (self.ends)().has_negative_numbers());
        match (has_minus, V::Number::IS_WHOLE) {
            (true, _) => Keyboard::SignedNumber,
            (false, true) => Keyboard::Number,
            (false, false) => Keyboard::Decimal,
        }
    }

    pub(super) fn problem(
        &self,
        is_required: bool,
        problem_in: Option<ProblemIn<V>>,
        is_off: Option<Read<bool>>,
    ) -> Memo<Option<String>> {
        let writing = self.clone();
        memo(move || {
            if is_off.as_ref().is_some_and(|is_off| is_off()) {
                return None;
            }
            let number = match writing.judge() {
                Judged::NotWhole => return Some(Phrase::EnterWholeNumber.text().to_owned()),
                Judged::Unfinished | Judged::Wrong => return Some(writing.words()),
                Judged::Nothing if is_required || !V::MAY_BE_NONE => return Some(writing.words()),
                Judged::Nothing => None,
                Judged::Right(number) => Some(number),
            };
            problem_in.as_ref()?(V::of(number)?)
        })
    }

    fn judge(&self) -> Judged<V::Number> {
        let reading = self
            .text
            .with(|text| read::<V::Number>(text, decimal_sign()));
        let reading = match (reading, self.decimals) {
            (Reading::Number(number), Some(decimals)) => {
                let rounded = Number::read(&number.plain(Some(decimals)));
                Reading::Number(rounded.unwrap_or(number))
            }
            (reading, _) => reading,
        };
        (self.ends)().judge(reading)
    }

    fn meant(&self) -> V {
        let Shown { text, value } = self.shown.get_untracked();
        if self.text.with(|now| *now == text) {
            return value;
        }
        let number = match self.judge() {
            Judged::Right(number) => V::of(Some(number)),
            Judged::Nothing => V::of(None),
            Judged::Unfinished | Judged::Wrong | Judged::NotWhole => None,
        };
        number.unwrap_or(value)
    }

    fn show(&self, value: V) {
        let number = value.number();
        let text = number.map_or_else(String::new, |number| written(number, self.decimals));
        self.last_seen.set_untracked(value);
        self.shown.set_untracked(Shown {
            text: text.clone(),
            value,
        });
        self.text.set(text);
    }

    fn follow_both_ways(&self) {
        let typed = self.clone();
        effect(move || {
            let value = typed.meant();
            if typed.value.get_untracked() != value {
                typed.last_seen.set_untracked(value);
                typed.value.set(value);
            }
        });
        let changed = self.clone();
        effect(move || {
            let value = changed.value.get();
            if changed.last_seen.get_untracked() != value {
                changed.show(value);
            }
        });
    }

    // What more digits may repair is told once the field is left, and the rest at once.
    pub(super) fn tell_in_time(&self, problem: Memo<Option<String>>) {
        let writing = self.clone();
        let judged = memo(move || writing.judge());
        let (is_told, mut last) = (self.is_told, Judged::Nothing);
        effect(move || {
            let now = judged.get();
            let before = std::mem::replace(&mut last, now);
            let is_right = problem.with(Option::is_none);
            if matches!(now, Judged::Wrong | Judged::NotWhole) {
                is_told.set(true);
            } else if is_right || [before, now].contains(&Judged::Nothing) {
                is_told.set(false);
            }
        });
    }

    pub(super) fn leave(&self, problem: Memo<Option<String>>) {
        let is_settled = matches!(untrack(|| self.judge()), Judged::Right(_) | Judged::Nothing);
        if is_settled {
            self.show(self.value.get_untracked());
        }
        let is_empty = self.text.with_untracked(String::is_empty);
        if !is_empty && problem.with_untracked(Option::is_some) {
            self.is_told.set(true);
        }
    }

    fn words(&self) -> String {
        (self.ends)().words(|number| written(number, self.decimals))
    }
}

fn written<T: Number>(number: T, decimals: Option<u8>) -> String {
    localized(&number.plain(decimals))
}

fn decimal_sign() -> char {
    if localized(".") == "," { ',' } else { '.' }
}
