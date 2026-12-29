//! The amounts of a whole, with those of one name added up.

use std::rc::Rc;

use aratu_components::theme;
use aratu_ui::Rgba;

use crate::colors;
use crate::order::from_the_least;
use crate::words::Word;

const MOST_PARTS: usize = 8;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Part {
    pub(crate) name: Rc<str>,
    pub(crate) amount: f64,
    pub(crate) first_item: Option<usize>,
    own_color: Option<Rgba>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Whole {
    pub(crate) parts: Vec<Part>,
    pub(crate) sum: f64,
}

impl Whole {
    pub(crate) fn new(read: impl Iterator<Item = (String, f64, Option<Rgba>)>) -> Self {
        let mut parts: Vec<Part> = Vec::new();
        for (item, (name, amount, own_color)) in read.enumerate() {
            let amount = if amount.is_finite() {
                amount.max(0.0)
            } else {
                0.0
            };
            if let Some(part) = parts.iter_mut().find(|part| *part.name == *name) {
                part.amount += amount;
            } else {
                parts.push(Part {
                    name: name.into(),
                    amount,
                    first_item: Some(item),
                    own_color,
                });
            }
        }
        let sum = parts.iter().map(|part| part.amount).sum();
        Self { parts, sum }
    }

    pub(crate) fn with_the_small_ones_together(mut self) -> Self {
        if self.parts.len() > MOST_PARTS {
            let mut room = MOST_PARTS - 1;
            let amounts: Vec<f64> = self.parts.iter().map(|part| part.amount).collect();
            let least = amounts[from_the_least(&amounts)[amounts.len() - room]];
            let mut rest = 0.0;
            self.parts.retain(|part| {
                let stays = part.amount >= least && room > 0;
                if stays {
                    room -= 1;
                } else {
                    rest += part.amount;
                }
                stays
            });
            self.parts.push(Part {
                name: Word::Other.text().into(),
                amount: rest,
                first_item: None,
                own_color: None,
            });
        }
        self
    }

    pub(crate) fn share(&self, at: usize) -> f64 {
        if self.sum > 0.0 {
            self.parts[at].amount / self.sum
        } else {
            0.0
        }
    }

    // Whole numbers that are a hundred together: what is left goes to those that lost most of it.
    pub(crate) fn percentages(&self) -> Vec<u32> {
        let exact = |at| self.share(at) * 100.0;
        let mut whole: Vec<u32> = (0..self.parts.len()).map(|at| exact(at) as u32).collect();
        let lost: Vec<f64> = (0..whole.len()).map(|at| -exact(at).fract()).collect();
        let sum = if self.sum > 0.0 { 100 } else { 0 };
        let left = sum - whole.iter().sum::<u32>().min(sum);
        for at in from_the_least(&lost).into_iter().take(left as usize) {
            whole[at] += 1;
        }
        whole
    }

    pub(crate) fn color(&self, at: usize) -> Rgba {
        let part = &self.parts[at];
        match part.own_color {
            Some(color) => color,
            None if part.first_item.is_none() => theme::muted_text(),
            None => colors::nth(at),
        }
    }

    // Where the parts are apart, each with its name, they are of one color.
    pub(crate) fn color_of_all(&self, at: usize) -> Rgba {
        self.parts[at].own_color.unwrap_or_else(theme::accent)
    }

    pub(crate) fn part_named(&self, name: &str) -> Option<usize> {
        self.parts.iter().position(|part| *part.name == *name)
    }

    pub(crate) fn part_of(&self, item: usize) -> Option<usize> {
        self.parts
            .iter()
            .position(|part| part.first_item == Some(item))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    pub(crate) fn whole(amounts: &[(&str, f64)]) -> Whole {
        let read = amounts
            .iter()
            .map(|(name, amount)| ((*name).to_owned(), *amount, None));
        Whole::new(read).with_the_small_ones_together()
    }

    #[test]
    fn those_of_one_name_are_one_part() {
        let whole = whole(&[
            ("Food", 10.0),
            ("Rent", 60.0),
            ("Food", 30.0),
            ("Lost", -5.0),
        ]);
        let amounts: Vec<f64> = whole.parts.iter().map(|part| part.amount).collect();
        assert_eq!((amounts, whole.sum), (vec![40.0, 60.0, 0.0], 100.0));
        assert_eq!([whole.share(0), whole.share(2)], [0.4, 0.0]);
        assert_eq!(
            [0, 1, 2].map(|item| whole.part_of(item)),
            [Some(0), Some(1), None]
        );
    }

    #[test]
    fn percentages_are_a_hundred_together() {
        let thirds = whole(&[("a", 1.0), ("b", 1.0), ("c", 1.0)]);
        assert_eq!(thirds.percentages(), [34, 33, 33]);
        let sleep = whole(&[("Deep", 10.0), ("Dreams", 11.7), ("Light", 29.4)]);
        assert_eq!(sleep.percentages(), [20, 23, 57]);
        assert_eq!(whole(&[("a", 0.0), ("b", 0.0)]).percentages(), [0, 0]);
        assert_eq!(whole(&[("a", 0.1)]).percentages(), [100]);
    }

    #[test]
    fn the_smallest_of_many_are_together() {
        let names = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j"];
        let amounts = [9.0, 1.0, 8.0, 7.0, 2.0, 6.0, 5.0, 4.0, 3.0, 3.0];
        let many: Vec<_> = names.into_iter().zip(amounts).collect();
        let all = whole(&many);
        let names: Vec<&str> = all.parts.iter().map(|part| &*part.name).collect();
        assert_eq!(names, ["a", "c", "d", "f", "g", "h", "i", "Other"]);
        assert_eq!((all.parts[7].amount, all.parts[7].first_item), (6.0, None));
        assert_eq!((all.sum, whole(&many[..8]).parts.len()), (48.0, 8));
    }
}
