use std::collections::HashMap;

use crate::Access;

/// The numbers Android knows what is read by: one each, kept for as long as it is told.
#[derive(Debug, Default)]
pub(crate) struct Numbers {
    given: HashMap<(u64, u64), i32>,
    next: i32,
}

impl Numbers {
    /// The number of each of what is read now, new for what was not read before.
    pub(crate) fn follow(&mut self, read: &[Access]) -> Vec<i32> {
        let before = std::mem::take(&mut self.given);
        let mut numbers = Vec::with_capacity(read.len());
        for access in read {
            let told = (access.id, access.row);
            let number = before.get(&told).copied().unwrap_or_else(|| {
                let next = self.next;
                self.next = next.wrapping_add(1).max(0);
                next
            });
            self.given.insert(told, number);
            numbers.push(number);
        }
        numbers
    }

    /// The element a number was given to, if it is still told.
    pub(crate) fn id(&self, number: i32) -> Option<u64> {
        let given = self.given.iter().find(|(_, given)| **given == number);
        given.map(|((id, _), _)| *id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AccessState, Role};

    fn told(id: u64, row: u64) -> Access {
        Access {
            id,
            row,
            frame: [0.0; 4],
            role: Role::Text,
            label: String::new(),
            value: String::new(),
            field: None,
            scroll: None,
            inside: None,
            state: AccessState::default(),
            index: None,
        }
    }

    #[test]
    fn a_number_goes_with_what_an_element_shows_for_as_long_as_it_is_told() {
        let mut numbers = Numbers::default();
        assert_eq!(numbers.follow(&[told(7, 1), told(8, 2)]), [0, 1]);
        assert_eq!(numbers.id(1), Some(8));

        let turned = numbers.follow(&[told(8, 2), told(7, 3), told(9, 0)]);
        assert_eq!(
            turned,
            [1, 2, 3],
            "the element of the first row shows another"
        );
        assert_eq!(numbers.id(0), None);
        assert_eq!(numbers.id(2), Some(7));

        assert_eq!(numbers.follow(&[told(7, 1)]), [4], "what comes back is new");
    }
}
