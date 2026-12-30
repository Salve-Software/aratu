use std::collections::HashMap;

use crate::Access;

#[derive(Debug, Default)]
pub(crate) struct AccessIds {
    given: HashMap<(u64, u64), i32>,
    next: i32,
}

impl AccessIds {
    pub(crate) fn assign(&mut self, read: &[Access]) -> Vec<i32> {
        let before = std::mem::take(&mut self.given);
        let mut numbers = Vec::with_capacity(read.len());
        for access in read {
            let key = (access.id, access.row);
            let number = before.get(&key).copied().unwrap_or_else(|| {
                let next = self.next;
                self.next = next.wrapping_add(1).max(0);
                next
            });
            self.given.insert(key, number);
            numbers.push(number);
        }
        numbers
    }

    pub(crate) fn id(&self, number: i32) -> Option<u64> {
        let given = self.given.iter().find(|(_, given)| **given == number);
        given.map(|((id, _), _)| *id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{AccessState, Role};

    fn access(id: u64, row: u64) -> Access {
        Access {
            id,
            row,
            frame: [0.0; 4],
            role: Role::Text,
            role_name: "",
            label: String::new(),
            value: String::new(),
            hint: String::new(),
            field: None,
            scroll: None,
            scroller: None,
            state: AccessState::default(),
            actions: Vec::new(),
            index: None,
            column: None,
        }
    }

    #[test]
    fn a_number_goes_with_what_an_element_shows_for_as_long_as_it_is_told() {
        let mut numbers = AccessIds::default();
        assert_eq!(numbers.assign(&[access(7, 1), access(8, 2)]), [0, 1]);
        assert_eq!(numbers.id(1), Some(8));

        let turned = numbers.assign(&[access(8, 2), access(7, 3), access(9, 0)]);
        assert_eq!(
            turned,
            [1, 2, 3],
            "the element of the first row shows another"
        );
        assert_eq!(numbers.id(0), None);
        assert_eq!(numbers.id(2), Some(7));

        assert_eq!(
            numbers.assign(&[access(7, 1)]),
            [4],
            "what comes back is new"
        );
    }
}
