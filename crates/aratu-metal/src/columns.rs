use std::cell::RefCell;
use std::ops::Range;

use objc2_metal::MTLBuffer;

use crate::gpu::{Buffer, Error, copy, write};

const PAGE: usize = 4_096;
const FRAMES_A_SPARE_IS_KEPT: u64 = 240;

struct Copy {
    buffer: Buffer,
    used: u64,
    stale_pages: Vec<bool>,
}

impl Copy {
    fn new(buffer: Buffer) -> Self {
        let pages = buffer.length().div_ceil(PAGE);
        Self {
            buffer,
            used: 0,
            stale_pages: vec![true; pages],
        }
    }

    fn catch_up_with(&mut self, current: &Self) {
        let length = self.buffer.length();
        let mut page = 0;
        for run in self.stale_pages.chunk_by(|page, next| page == next) {
            let start = page;
            page += run.len();
            if run[0] {
                let range = start * PAGE..(page * PAGE).min(length);
                copy(&current.buffer, &self.buffer, range);
            }
        }
        self.stale_pages.fill(false);
    }
}

fn pages(bytes: Range<usize>) -> Range<usize> {
    bytes.start / PAGE..bytes.end.div_ceil(PAGE)
}

// The GPU could copy the writes instead, but its driver holds 50 MB from the first copy on.
pub(crate) struct Columns {
    copies: RefCell<Vec<Copy>>,
}

impl Columns {
    pub(crate) fn new(buffer: Buffer) -> Self {
        let copies = RefCell::new(vec![Copy::new(buffer)]);
        Self { copies }
    }

    pub(crate) fn write(&self, at: usize, bytes: &[u8]) {
        let mut copies = self.copies.borrow_mut();
        let Some((current, spares)) = copies.split_first_mut() else {
            return;
        };
        write(&current.buffer, at, bytes);
        for spare in spares {
            spare.stale_pages[pages(at..at + bytes.len())].fill(true);
        }
    }

    pub(crate) fn swap_for_a_free_copy(
        &self,
        completed: u64,
        make: impl FnOnce(usize) -> Result<Buffer, Error>,
    ) -> Result<(), Error> {
        let mut copies = self.copies.borrow_mut();
        let free = copies.iter().position(|copy| copy.used <= completed);
        let free = match free {
            Some(0) => return Ok(()),
            Some(free) => free,
            None => {
                let length = copies[0].buffer.length();
                copies.push(Copy::new(make(length)?));
                copies.len() - 1
            }
        };
        let (current, spares) = copies.split_at_mut(free);
        spares[0].catch_up_with(&current[0]);
        copies.swap(0, free);
        Ok(())
    }

    pub(crate) fn drawn_by(&self, frame: u64) -> Buffer {
        let mut copies = self.copies.borrow_mut();
        copies[0].used = frame;
        copies.retain(|copy| copy.used + FRAMES_A_SPARE_IS_KEPT >= frame);
        copies[0].buffer.clone()
    }
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use super::*;
    use crate::gpu::Gpu;

    const SPANS: usize = 7;
    const SPAN: usize = PAGE - 300;

    fn bytes(buffer: &Buffer) -> &[u8] {
        // SAFETY: the memory is readable, and nothing writes to it during the comparison.
        unsafe { std::slice::from_raw_parts(buffer.contents().cast().as_ptr(), buffer.length()) }
    }

    struct Drawn {
        buffer: Buffer,
        expected: Vec<u8>,
        spans: Vec<usize>,
    }

    impl Drawn {
        fn check(&self, step: usize) {
            for span in &self.spans {
                let range = span * SPAN..(span + 1) * SPAN;
                let same = bytes(&self.buffer)[range.clone()] == self.expected[range];
                assert!(same, "step {step}: a frame in flight saw another write");
            }
        }
    }

    #[test]
    fn random_writes_reach_the_next_frame_and_never_one_in_flight() {
        let Ok(gpu) = Gpu::new() else {
            return;
        };
        let mut seed = 0x9e37_79b9_7f4a_7c15_u64;
        let mut random = move |below: usize| {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            (seed % below as u64) as usize
        };
        let columns = Columns::new(gpu.shared_buffer(SPANS * SPAN).expect("a buffer"));
        let mut expected = vec![0; SPANS * SPAN];
        columns.write(0, &expected);
        let (mut frame, mut completed) = (0, 0);
        let mut read_by = [0; SPANS];
        let mut flying: VecDeque<Drawn> = VecDeque::new();
        for step in 0..20_000 {
            match random(8) {
                0..5 => {
                    let span = random(SPANS);
                    let start = random(SPAN);
                    let length = 1 + random((SPAN - start).min(200));
                    let written = vec![step as u8; length];
                    let at = span * SPAN + start;
                    if read_by[span] > completed {
                        let swapped = columns
                            .swap_for_a_free_copy(completed, |length| gpu.shared_buffer(length));
                        swapped.expect("another buffer");
                        read_by[span] = frame + 1;
                    }
                    columns.write(at, &written);
                    expected[at..at + length].copy_from_slice(&written);
                }
                5 if flying.len() < 3 => {
                    frame += 1;
                    let buffer = columns.drawn_by(frame);
                    assert!(
                        bytes(&buffer) == expected,
                        "step {step}: a write is missing"
                    );
                    let spans: Vec<usize> = (0..SPANS).filter(|_| random(3) > 0).collect();
                    for span in &spans {
                        read_by[*span] = frame;
                    }
                    flying.push_back(Drawn {
                        buffer,
                        expected: expected.clone(),
                        spans,
                    });
                }
                _ => {
                    if let Some(done) = flying.pop_front() {
                        done.check(step);
                        completed += 1;
                    }
                }
            }
        }
        let copies = columns.copies.borrow().len();
        assert!(
            (2..=4).contains(&copies),
            "{copies} copies for 3 frames in flight"
        );
    }

    #[test]
    fn a_spare_copy_goes_after_a_while_without_need() {
        let Ok(gpu) = Gpu::new() else {
            return;
        };
        let columns = Columns::new(gpu.shared_buffer(PAGE).expect("a buffer"));
        columns.drawn_by(1);
        let swapped = columns.swap_for_a_free_copy(0, |length| gpu.shared_buffer(length));
        swapped.expect("another buffer");
        columns.drawn_by(2);
        assert_eq!(columns.copies.borrow().len(), 2);

        columns.drawn_by(2 + FRAMES_A_SPARE_IS_KEPT);
        assert_eq!(columns.copies.borrow().len(), 1);
    }
}
