//! Staging buffers for data that frames copy when they start.

const MIN_BUFFER_BYTES: u64 = 128 << 10;
const ALIGN: u64 = 16;

struct StagingBuffer<B> {
    buffer: B,
    length: u64,
    used: u64,
}

/// Buffers reused once the GPU is done with them.
pub struct Staging<B> {
    open: Vec<StagingBuffer<B>>,
    flying: Vec<(u64, StagingBuffer<B>)>,
    spare: Option<StagingBuffer<B>>,
}

impl<B> Default for Staging<B> {
    fn default() -> Self {
        Self {
            open: Vec::new(),
            flying: Vec::new(),
            spare: None,
        }
    }
}

impl<B> Staging<B> {
    /// Reserves space for the next frame; returns a buffer and the offset in it.
    pub fn reserve<E>(
        &mut self,
        bytes: u64,
        make: impl FnOnce(u64) -> Result<B, E>,
    ) -> Result<(&B, u64), E> {
        let has_room = |shelf: &StagingBuffer<B>| shelf.used + bytes <= shelf.length;
        if !self.open.last().is_some_and(has_room) {
            let shelf = match self.spare.take_if(|spare| has_room(spare)) {
                Some(spare) => spare,
                None => {
                    let length = bytes.max(MIN_BUFFER_BYTES);
                    StagingBuffer {
                        buffer: make(length)?,
                        length,
                        used: 0,
                    }
                }
            };
            self.open.push(shelf);
        }
        let shelf = self.open.last_mut().expect("a shelf with room is there");
        let at = shelf.used;
        shelf.used = (at + bytes).next_multiple_of(ALIGN);
        Ok((&shelf.buffer, at))
    }

    /// Assigns everything reserved so far to a frame.
    pub fn seal(&mut self, frame: u64) {
        self.flying
            .extend(self.open.drain(..).map(|shelf| (frame, shelf)));
    }

    /// Takes back the buffers that no frame uses, and keeps one.
    pub fn reclaim(&mut self, uses: impl Fn(u64) -> bool) {
        for (_, shelf) in self.flying.extract_if(.., |(frame, _)| !uses(*frame)) {
            if self.spare.is_none() && shelf.length == MIN_BUFFER_BYTES {
                self.spare = Some(StagingBuffer { used: 0, ..shelf });
            }
        }
    }

    /// Frees every buffer; no frame may be using them.
    pub fn free(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn room(staging: &mut Staging<u64>, bytes: u64) -> (u64, u64) {
        let made = staging.reserve(bytes, Ok::<_, ()>);
        made.map(|(buffer, at)| (*buffer, at)).expect("room")
    }

    #[test]
    fn what_a_frame_copies_shares_a_buffer_until_it_is_full() {
        let mut staging = Staging::default();
        assert_eq!(room(&mut staging, 20), (MIN_BUFFER_BYTES, 0));
        assert_eq!(room(&mut staging, 4), (MIN_BUFFER_BYTES, 32), "aligned");
        assert_eq!(
            room(&mut staging, MIN_BUFFER_BYTES),
            (MIN_BUFFER_BYTES, 0),
            "in another"
        );
        assert_eq!(
            room(&mut staging, 3 * MIN_BUFFER_BYTES),
            (3 * MIN_BUFFER_BYTES, 0)
        );
        assert_eq!(staging.open.len(), 3);
    }

    #[test]
    fn a_buffer_is_filled_again_once_its_frame_is_done() {
        let mut staging = Staging::default();
        room(&mut staging, 16);
        room(&mut staging, 2 * MIN_BUFFER_BYTES);
        staging.seal(1);
        staging.reclaim(|frame| frame > 0);
        assert!(staging.spare.is_none() && staging.flying.len() == 2);

        staging.reclaim(|frame| frame > 1);
        assert!(staging.flying.is_empty());
        let again = staging.reserve(16, |_| Err("there is one to spare"));
        assert_eq!(again, Ok((&MIN_BUFFER_BYTES, 0)));
    }
}
