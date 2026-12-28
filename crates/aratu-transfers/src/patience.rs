//! When a transfer that broke is tried again, and when no more.

use std::time::Duration;

const FIRST_PAUSE: Duration = Duration::from_millis(500);
const MOST_BREAKS: u32 = 10;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Patience(pub(crate) u32);

impl Patience {
    // For a break while there is a network. A try that brought something begins with a new one.
    pub(crate) fn pause(&mut self) -> Option<Duration> {
        self.0 += 1;
        (self.0 <= MOST_BREAKS).then(|| FIRST_PAUSE * (1 << (self.0 - 1)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_waits_twice_as_long_each_time_and_ends() {
        let mut patience = Patience::default();
        let pauses: Vec<Duration> = std::iter::from_fn(|| patience.pause()).collect();
        assert!(pauses.windows(2).all(|pair| pair[1] == pair[0] * 2));
        let all: Duration = pauses.iter().sum();
        assert_eq!(all, Duration::from_millis(511_500));
    }
}
