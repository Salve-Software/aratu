//! A patch as bytes. Its numbers are short if they are small, and most of them say how far one is from the last.

use crate::patch::{
    Damaged, Data, Function, OfSystem, OfThread, Patch, Reference, Root, To, Way, Words,
};

/// The kind of patch that this version reads and writes. An app of the store takes those of its own.
#[doc(hidden)]
pub const KIND: &str = "aratu p1";
const WAYS: [Way; 3] = [Way::Whole, Way::Page, Way::InPage];
const PLACES: u64 = 4;
const KINDS_OF_WORDS: u64 = 2;
const INSTRUCTION: u64 = 4;

impl Patch {
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut out = Writer(KIND.into());
        out.number(self.number.into());
        out.number(self.needs_a_start.into());
        out.bytes(&self.build);
        out.bytes(&self.new_build);
        out.all(&self.libraries, |out, name| out.bytes(name.as_bytes()));
        out.all(&self.of_system, |out, one| {
            out.number(one.may_be_missing.into());
            out.bytes(one.name.as_bytes());
        });
        let (mut next, mut moved) = (0, 0);
        out.all(&self.functions, |out, function| {
            out.all(&function.pieces, |out, piece| match piece {
                Words::Own(words) => out.number(words.len() as u64 * KINDS_OF_WORDS),
                Words::OfProgram { start, count } => {
                    out.number(u64::from(*count) * KINDS_OF_WORDS + 1);
                    out.distance(next, *start);
                    next = start + u64::from(*count) * INSTRUCTION;
                }
            });
            let there = place_in_program(&function.pieces);
            out.distance(there.saturating_add_signed(moved), function.place);
            moved = function.place.wrapping_sub(there) as i64;
        });
        for piece in self.functions.iter().flat_map(|function| &function.pieces) {
            if let Words::Own(words) = piece {
                let words = words.iter().flat_map(|word| word.to_le_bytes());
                out.0.extend(words);
            }
        }
        for function in &self.functions {
            out.references(&function.references);
        }
        out.data(&self.data);
        out.all(&self.roots, |out, root| {
            out.bytes(root.name.as_bytes());
            out.number(root.function.into());
            out.number(root.place);
        });
        out.0
    }

    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Damaged> {
        let mut read = Reader(bytes);
        if read.take(KIND.len())? != KIND.as_bytes() {
            return Err(Damaged);
        }
        let number = read.small()?;
        let needs_a_start = read.number()? != 0;
        let build = read.bytes()?.to_vec();
        let new_build = read.bytes()?.to_vec();
        let libraries = read.all(Reader::text)?;
        let of_system = read.all(|read| {
            Ok(OfSystem {
                may_be_missing: read.number()? == 1,
                name: read.text()?,
            })
        })?;
        let (mut next, mut moved) = (0, 0);
        let mut functions = read.all(|read| {
            let pieces = read.all(|read| read.piece(&mut next))?;
            let there = place_in_program(&pieces);
            let place = read.distance(there.saturating_add_signed(moved))?;
            moved = place.wrapping_sub(there) as i64;
            let references = Vec::new();
            Ok(Function {
                place,
                pieces,
                references,
            })
        })?;
        for piece in functions
            .iter_mut()
            .flat_map(|function| &mut function.pieces)
        {
            if let Words::Own(words) = piece {
                read.words(words)?;
            }
        }
        for function in &mut functions {
            function.references = read.references(function.count() as u64)?;
        }
        let data = read.data()?;
        let roots = read.all(|read| {
            Ok(Root {
                name: read.text()?,
                function: read.small()?,
                place: read.number()?,
            })
        })?;
        let patch = Self {
            number,
            needs_a_start,
            build,
            new_build,
            roots,
            functions,
            data,
            libraries,
            of_system,
        };
        (read.0.is_empty() && patch.leads_only_to_its_own())
            .then_some(patch)
            .ok_or(Damaged)
    }

    fn leads_only_to_its_own(&self) -> bool {
        let is_there = |to: &To| match *to {
            To::Program(_) => true,
            To::Function(number) => (number as usize) < self.functions.len(),
            To::Data(place) => place <= self.data.size,
            To::System(number) => (number as usize) < self.of_system.len(),
        };
        let of_code = self.functions.iter().flat_map(|one| &one.references);
        let of_data = self.data.pointers.iter().map(|(_, to)| to);
        let OfThread { start, size, .. } = self.data.of_thread;
        let is_inside = |place: u64| {
            place
                .checked_add(8)
                .is_some_and(|end| end <= self.data.size)
        };
        let mut roots = self.roots.iter().map(|root| To::Function(root.function));
        of_code.map(|reference| &reference.to).all(is_there)
            && { of_data }.all(is_there)
            && roots.all(|to| is_there(&to))
            && self.data.pointers.iter().all(|(at, _)| is_inside(*at))
            && start
                .checked_add(size)
                .is_some_and(|end| end <= self.data.size)
            && self
                .data
                .of_thread
                .places
                .iter()
                .all(|(at, inside)| at.checked_add(16).is_some_and(is_inside) && *inside <= size)
    }
}

// The new build has a function about as far from there as the one before it.
fn place_in_program(pieces: &[Words]) -> u64 {
    let mut places = pieces.iter().filter_map(|piece| match piece {
        Words::OfProgram { start, .. } => Some(*start),
        Words::Own(_) => None,
    });
    places.next().unwrap_or_default()
}

struct Writer(Vec<u8>);

impl Writer {
    fn number(&mut self, mut number: u64) {
        while number >= 0x80 {
            self.0.push(number as u8 | 0x80);
            number >>= 7;
        }
        self.0.push(number as u8);
    }

    fn distance(&mut self, from: u64, to: u64) {
        let away = to.wrapping_sub(from) as i64;
        self.number((away << 1 ^ away >> 63) as u64);
    }

    fn bytes(&mut self, bytes: &[u8]) {
        self.number(bytes.len() as u64);
        self.0.extend(bytes);
    }

    fn all<T>(&mut self, all: &[T], mut write: impl FnMut(&mut Self, &T)) {
        self.number(all.len() as u64);
        for one in all {
            write(self, one);
        }
    }

    fn to(&mut self, to: To, way: Way) {
        let (kind, number) = match to {
            To::Program(place) => (0, place),
            To::Function(number) => (1, number.into()),
            To::Data(place) => (2, place),
            To::System(number) => (3, number.into()),
        };
        self.number(way as u64 * PLACES + kind);
        self.number(number);
    }

    fn references(&mut self, references: &[Reference]) {
        let mut last = 0;
        self.all(references, |out, reference| {
            out.number((reference.word - last).into());
            out.to(reference.to, reference.way);
            last = reference.word;
        });
    }

    fn data(&mut self, data: &Data) {
        self.number(data.size);
        self.bytes(&data.bytes);
        let mut last = 0;
        self.all(&data.pointers, |out, (at, to)| {
            out.number(at - last);
            out.to(*to, Way::Whole);
            last = *at;
        });
        self.number(data.of_thread.start);
        self.number(data.of_thread.size);
        self.all(&data.of_thread.places, |out, (at, inside)| {
            out.number(*at);
            out.number(*inside);
        });
    }
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, length: usize) -> Result<&'a [u8], Damaged> {
        let (taken, rest) = self.0.split_at_checked(length).ok_or(Damaged)?;
        self.0 = rest;
        Ok(taken)
    }

    fn number(&mut self) -> Result<u64, Damaged> {
        let mut number = 0;
        for shift in (0..64).step_by(7) {
            let byte = u64::from(self.take(1)?[0]);
            number |= (byte & 0x7f) << shift;
            if byte < 0x80 {
                return Ok(number);
            }
        }
        Err(Damaged)
    }

    fn small(&mut self) -> Result<u32, Damaged> {
        self.number()?.try_into().map_err(|_| Damaged)
    }

    // Each of what is counted has a byte at least.
    fn count(&mut self) -> Result<usize, Damaged> {
        let count = usize::try_from(self.number()?).map_err(|_| Damaged)?;
        (count <= self.0.len()).then_some(count).ok_or(Damaged)
    }

    fn bytes(&mut self) -> Result<&'a [u8], Damaged> {
        let length = self.count()?;
        self.take(length)
    }

    // The instructions of all functions come after what is said of them.
    fn piece(&mut self, next: &mut u64) -> Result<Words, Damaged> {
        let told = self.number()?;
        let count = u32::try_from(told / KINDS_OF_WORDS).map_err(|_| Damaged)?;
        if told % KINDS_OF_WORDS == 0 {
            let is_there = count as usize <= self.0.len();
            return is_there
                .then(|| Words::Own(vec![0; count as usize]))
                .ok_or(Damaged);
        }
        let start = self.distance(*next)?;
        let end = start.checked_add(u64::from(count) * INSTRUCTION);
        *next = end.ok_or(Damaged)?;
        Ok(Words::OfProgram { start, count })
    }

    fn words(&mut self, words: &mut [u32]) -> Result<(), Damaged> {
        let bytes = self.take(words.len().checked_mul(4).ok_or(Damaged)?)?;
        for (word, bytes) in words.iter_mut().zip(bytes.as_chunks().0) {
            *word = u32::from_le_bytes(*bytes);
        }
        Ok(())
    }

    fn distance(&mut self, from: u64) -> Result<u64, Damaged> {
        let away = self.number()?;
        let away = (away >> 1) as i64 ^ -((away & 1) as i64);
        from.checked_add_signed(away).ok_or(Damaged)
    }

    fn text(&mut self) -> Result<String, Damaged> {
        let text = str::from_utf8(self.bytes()?).map_err(|_| Damaged)?;
        Ok(text.to_owned())
    }

    fn all<T>(
        &mut self,
        mut read: impl FnMut(&mut Self) -> Result<T, Damaged>,
    ) -> Result<Vec<T>, Damaged> {
        (0..self.count()?).map(|_| read(self)).collect()
    }

    fn to(&mut self) -> Result<(Way, To), Damaged> {
        let kind = self.number()?;
        let way = *WAYS.get((kind / PLACES) as usize).ok_or(Damaged)?;
        let to = match kind % PLACES {
            0 => To::Program(self.number()?),
            1 => To::Function(self.small()?),
            2 => To::Data(self.number()?),
            _ => To::System(self.small()?),
        };
        Ok((way, to))
    }

    fn references(&mut self, words: u64) -> Result<Vec<Reference>, Damaged> {
        let mut next = 0;
        self.all(|read| {
            let word = u64::from(read.small()?) + next;
            let (way, to) = read.to()?;
            next = word;
            (word < words)
                .then_some(Reference {
                    word: word as u32,
                    way,
                    to,
                })
                .ok_or(Damaged)
        })
    }

    fn data(&mut self) -> Result<Data, Damaged> {
        let size = self.number()?;
        let bytes = self.bytes()?.to_vec();
        let mut next = 0_u64;
        let pointers = self.all(|read| {
            next = next.checked_add(read.number()?).ok_or(Damaged)?;
            Ok((next, read.to()?.1))
        })?;
        let of_thread = OfThread {
            start: self.number()?,
            size: self.number()?,
            places: self.all(|read| Ok((read.number()?, read.number()?)))?,
        };
        let data = Data {
            bytes,
            size,
            pointers,
            of_thread,
        };
        (data.bytes.len() as u64 <= size)
            .then_some(data)
            .ok_or(Damaged)
    }
}
