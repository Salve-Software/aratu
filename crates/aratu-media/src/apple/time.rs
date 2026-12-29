//! `CMTime`, a number of parts of a second.

use std::time::Duration;

use objc2::{Encode, Encoding};

const PARTS_OF_A_SECOND: i32 = 1_000_000;
const IS_VALID: u32 = 1;
const IS_WITHOUT_END: u32 = 1 << 2 | 1 << 3 | 1 << 4;

#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct MediaTime {
    value: i64,
    timescale: i32,
    flags: u32,
    epoch: i64,
}

// SAFETY: these are the fields of `CMTime`, in their order.
unsafe impl Encode for MediaTime {
    const ENCODING: Encoding = Encoding::Struct(
        "?",
        &[i64::ENCODING, i32::ENCODING, u32::ENCODING, i64::ENCODING],
    );
}

impl MediaTime {
    pub(super) const ZERO: Self = Self {
        value: 0,
        timescale: PARTS_OF_A_SECOND,
        flags: IS_VALID,
        epoch: 0,
    };

    pub(super) fn to_duration(self) -> Option<Duration> {
        let is_time = self.flags & (IS_VALID | IS_WITHOUT_END) == IS_VALID && self.timescale > 0;
        let seconds = self.value as f64 / f64::from(self.timescale);
        is_time.then(|| Duration::try_from_secs_f64(seconds.max(0.0)).ok())?
    }
}

impl From<Duration> for MediaTime {
    fn from(duration: Duration) -> Self {
        Self {
            value: i64::try_from(duration.as_micros()).unwrap_or(i64::MAX),
            ..Self::ZERO
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_time_goes_there_and_back() {
        let time = Duration::from_millis(61_250);
        assert_eq!(MediaTime::from(time).to_duration(), Some(time));
        let of_a_song = MediaTime {
            value: 44_100 * 3,
            timescale: 44_100,
            ..MediaTime::ZERO
        };
        assert_eq!(of_a_song.to_duration(), Some(Duration::from_secs(3)));
    }

    #[test]
    fn what_is_sent_live_has_no_duration() {
        for flags in [0, IS_VALID | 1 << 4, IS_VALID | 1 << 2] {
            let time = MediaTime {
                flags,
                ..MediaTime::ZERO
            };
            assert_eq!(time.to_duration(), None, "{flags}");
        }
    }
}
