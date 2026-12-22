//! Bytes on their way to memory that a frame on the GPU may still read.

/// Bytes a buffer has at least; one that is longer is not kept for later.
const LENGTH: u64 = 128 << 10;
/// What the start of each copy is a multiple of, enough for the format of any texel.
const ALIGN: u64 = 16;

struct Shelf<B> {
    buffer: B,
    length: u64,
    used: u64,
}

/// Buffers that a frame copies from as it starts, filled again once the GPU is done with it.
pub struct Staging<B> {
    open: Vec<Shelf<B>>,
    flying: Vec<(u64, Shelf<B>)>,
    spare: Option<Shelf<B>>,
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
    /// AtlasChange for bytes of the next frame: a buffer, maybe one of so many that `make` gives, and
    /// where in it.
    pub fn room<E>(
        &mut self,
        bytes: u64,
        make: impl FnOnce(u64) -> Result<B, E>,
    ) -> Result<(&B, u64), E> {
        let has_room = |shelf: &Shelf<B>| shelf.used + bytes <= shelf.length;
        if !self.open.last().is_some_and(has_room) {
            let shelf = match self.spare.take_if(|spare| has_room(spare)) {
                Some(spare) => spare,
                None => {
                    let length = bytes.max(LENGTH);
                    Shelf {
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

    /// The frame of this number is the only one that copies what was put so far.
    pub fn seal(&mut self, frame: u64) {
        self.flying
            .extend(self.open.drain(..).map(|shelf| (frame, shelf)));
    }

    /// Takes back the buffers no frame uses, and keeps one of them.
    pub fn follow(&mut self, uses: impl Fn(u64) -> bool) {
        for (_, shelf) in self.flying.extract_if(.., |(frame, _)| !uses(*frame)) {
            if self.spare.is_none() && shelf.length == LENGTH {
                self.spare = Some(Shelf { used: 0, ..shelf });
            }
        }
    }

    /// Lets go of the buffers, which no frame may be using.
    pub fn release(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn room(staging: &mut Staging<u64>, bytes: u64) -> (u64, u64) {
        let made = staging.room(bytes, Ok::<_, ()>);
        made.map(|(buffer, at)| (*buffer, at)).expect("room")
    }

    #[test]
    fn what_a_frame_copies_shares_a_buffer_until_it_is_full() {
        let mut staging = Staging::default();
        assert_eq!(room(&mut staging, 20), (LENGTH, 0));
        assert_eq!(room(&mut staging, 4), (LENGTH, 32), "aligned");
        assert_eq!(room(&mut staging, LENGTH), (LENGTH, 0), "in another");
        assert_eq!(room(&mut staging, 3 * LENGTH), (3 * LENGTH, 0));
        assert_eq!(staging.open.len(), 3);
    }

    #[test]
    fn a_buffer_is_filled_again_once_its_frame_is_done() {
        let mut staging = Staging::default();
        room(&mut staging, 16);
        room(&mut staging, 2 * LENGTH);
        staging.seal(1);
        staging.follow(|frame| frame > 0);
        assert!(staging.spare.is_none() && staging.flying.len() == 2);

        staging.follow(|frame| frame > 1);
        assert!(staging.flying.is_empty());
        let again = staging.room(16, |_| Err("there is one to spare"));
        assert_eq!(again, Ok((&LENGTH, 0)));
    }
}
