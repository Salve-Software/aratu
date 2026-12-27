//! How many steps an exploration takes.

#[derive(Clone, Copy, Debug)]
pub(crate) enum Steps {
    Exactly(usize),
    WhileNew {
        least: usize,
        last: usize,
        most: usize,
    },
}

impl Steps {
    pub(crate) fn are_enough(self, taken: usize, new_at: usize) -> bool {
        match self {
            Self::Exactly(steps) => taken >= steps,
            Self::WhileNew { least, last, most } => {
                taken >= most || taken >= least && taken - new_at >= last
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_app_is_explored_for_as_long_as_it_has_something_new() {
        let steps = Steps::WhileNew {
            least: 100,
            last: 40,
            most: 300,
        };
        assert!(!steps.are_enough(99, 0));
        assert!(steps.are_enough(100, 60), "nothing new for 40 steps");
        assert!(!steps.are_enough(100, 61));
        assert!(!steps.are_enough(299, 298));
        assert!(steps.are_enough(300, 300), "it has to end");
    }
}
