//! Reads the rules of a font from its tables `GSUB` and `GPOS`, as far as it takes to tell whether
//! one could do something in a text made of some glyphs. `None` is what cannot be told.

use read_fonts::types::Tag;

const NO_FEATURE: u16 = u16::MAX;
const IGNORES_BASES_OR_LIGATURES: u16 = 2 | 4;

// Offsets in a table start at it, so each goes on to the end of the one that it is in.
#[derive(Clone, Copy)]
pub(super) struct Table<'a>(pub(super) &'a [u8]);

#[derive(Clone, Copy, PartialEq)]
pub(super) enum TableKind {
    Substitutions,
    Positions,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum RuleKind {
    Ligature,
    Pair,
    Context,
    ChainedContext,
    Other,
}

pub(super) struct Lookup<'a> {
    pub(super) kind: RuleKind,
    ignores_letters: bool,
    subtables: Vec<Table<'a>>,
}

#[derive(Clone, Default)]
pub(super) struct GlyphSet(Vec<u64>);

impl GlyphSet {
    pub(super) fn with(&self, glyphs: &[u16]) -> Self {
        let mut all = self.clone();
        let last = glyphs.iter().max().map_or(0, |last| usize::from(last / 64));
        all.0.resize(all.0.len().max(last + 1), 0);
        for glyph in glyphs {
            all.0[usize::from(glyph / 64)] |= 1 << (glyph % 64);
        }
        all
    }

    pub(super) fn has(&self, glyph: u16) -> bool {
        let bits = self.0.get(usize::from(glyph / 64));
        bits.is_some_and(|bits| bits >> (glyph % 64) & 1 == 1)
    }

    fn has_any(&self, glyphs: impl IntoIterator<Item = u16>) -> bool {
        glyphs.into_iter().any(|glyph| self.has(glyph))
    }
}

impl<'a> Table<'a> {
    fn number(self, at: usize) -> Option<u16> {
        let bytes = self.0.get(at..)?.first_chunk()?;
        Some(u16::from_be_bytes(*bytes))
    }

    fn long_number(self, at: usize) -> Option<usize> {
        let bytes = self.0.get(at..)?.first_chunk()?;
        usize::try_from(u32::from_be_bytes(*bytes)).ok()
    }

    fn numbers(self, at: usize, count: usize) -> Option<Vec<u16>> {
        let (numbers, _) = self.0.get(at..)?.get(..2 * count)?.as_chunks();
        Some(
            numbers
                .iter()
                .map(|bytes| u16::from_be_bytes(*bytes))
                .collect(),
        )
    }

    fn list(self, at: usize) -> Option<Vec<u16>> {
        self.numbers(at + 2, usize::from(self.number(at)?))
    }

    fn from(self, offset: usize) -> Option<Self> {
        self.0.get(offset..).map(Self)
    }

    fn table(self, at: usize) -> Option<Self> {
        self.from(usize::from(self.number(at)?))
    }

    fn tables(self, at: usize) -> Option<Vec<(usize, Self)>> {
        let offsets = self.list(at)?.into_iter().enumerate();
        let tables = offsets.filter(|(_, offset)| *offset > 0);
        tables
            .map(|(index, offset)| Some((index, self.from(usize::from(offset))?)))
            .collect()
    }

    fn tagged_table(self, index: usize) -> Option<(Tag, Self)> {
        let at = 2 + 6 * index;
        let tag = Tag::new(self.0.get(at..)?.first_chunk()?);
        Some((tag, self.table(at + 4)?))
    }

    pub(super) fn lookups(
        self,
        kind: TableKind,
        is_on: impl Fn(Tag) -> bool,
    ) -> Option<Vec<Lookup<'a>>> {
        if self.number(0)? != 1 || self.number(2)? > 1 {
            return None;
        }
        let features = self.features(is_on)?;
        let mut indices = self.lookups_of_variations(&features)?;
        for feature in features {
            let (_, feature) = self.table(6)?.tagged_table(usize::from(feature))?;
            indices.extend(feature.list(2)?);
        }
        let (all, mut lookups) = (self.table(8)?, Vec::new());
        for (at, index) in indices.iter().enumerate() {
            if !indices[..at].contains(index) {
                let lookup = all.table(2 + 2 * usize::from(*index))?;
                lookups.push(lookup.lookup(kind)?);
            }
        }
        Some(lookups)
    }

    fn features(self, is_on: impl Fn(Tag) -> bool) -> Option<Vec<u16>> {
        let [scripts, features] = [self.table(4)?, self.table(6)?];
        let mut on = Vec::new();
        for index in 0..usize::from(scripts.number(0)?) {
            let (_, script) = scripts.tagged_table(index)?;
            if script.number(0)? == 0 {
                continue;
            }
            let system = script.table(0)?;
            let required = system.number(2)?;
            for feature in system.list(4)? {
                let (tag, _) = features.tagged_table(usize::from(feature))?;
                on.extend(is_on(tag).then_some(feature));
            }
            if required != NO_FEATURE {
                on.push(required);
            }
        }
        Some(on)
    }

    fn lookups_of_variations(self, features: &[u16]) -> Option<Vec<u16>> {
        let offset = if self.number(2)? == 1 {
            self.long_number(10)?
        } else {
            0
        };
        let mut lookups = Vec::new();
        if offset == 0 {
            return Some(lookups);
        }
        let variations = self.from(offset)?;
        if variations.number(2)? != 0 {
            return None;
        }
        for index in 0..variations.long_number(4)? {
            let changes = variations.from(variations.long_number(8 + 8 * index + 4)?)?;
            for index in 0..usize::from(changes.number(4)?) {
                let at = 6 + 6 * index;
                if features.contains(&changes.number(at)?) {
                    let feature = changes.from(changes.long_number(at + 2)?)?;
                    lookups.extend(feature.list(2)?);
                }
            }
        }
        Some(lookups)
    }

    fn lookup(self, of: TableKind) -> Option<Lookup<'a>> {
        let mut number = self.number(0)?;
        let subtables = self.tables(4)?.into_iter().map(|(_, table)| table);
        let mut subtables: Vec<_> = subtables.collect();
        let (is_placing, extension) = match of {
            TableKind::Substitutions => (false, 7),
            TableKind::Positions => (true, 9),
        };
        if number == extension {
            number = subtables.first()?.number(2)?;
            for table in &mut subtables {
                *table = table.from(table.long_number(4)?)?;
            }
        }
        let ignores_letters = self.number(2)? & IGNORES_BASES_OR_LIGATURES != 0;
        let kind = match (is_placing, number) {
            (false, 4) if !ignores_letters => RuleKind::Ligature,
            (true, 2) => RuleKind::Pair,
            (false, 5) | (true, 7) => RuleKind::Context,
            (false, 6) | (true, 8) => RuleKind::ChainedContext,
            _ => RuleKind::Other,
        };
        Some(Lookup {
            kind,
            ignores_letters,
            subtables,
        })
    }

    fn covered(self) -> Option<Vec<u16>> {
        match self.number(0)? {
            1 => self.list(2),
            2 => {
                let ranges = self.numbers(4, 3 * usize::from(self.number(2)?))?;
                let ranges = ranges.chunks_exact(3);
                Some(ranges.flat_map(|range| range[0]..=range[1]).collect())
            }
            _ => None,
        }
    }

    // Glyphs that a table does not name are of the class 0.
    fn classes(self, at: usize, glyphs: &GlyphSet) -> Option<Vec<u16>> {
        let mut classes = vec![0];
        if self.number(at)? == 0 {
            return Some(classes);
        }
        let table = self.table(at)?;
        match table.number(0)? {
            1 => {
                let named = (table.number(2)?..).zip(table.list(4)?);
                let present = named.filter(|(glyph, _)| glyphs.has(*glyph));
                classes.extend(present.map(|(_, class)| class));
            }
            2 => {
                let ranges = table.numbers(4, 3 * usize::from(table.number(2)?))?;
                let ranges = ranges.chunks_exact(3);
                let present = ranges.filter(|range| glyphs.has_any(range[0]..=range[1]));
                classes.extend(present.map(|range| range[2]));
            }
            _ => return None,
        }
        Some(classes)
    }

    fn before_within_and_after(
        self,
        at: usize,
        is_chained: bool,
        skipped: usize,
    ) -> Option<[Vec<u16>; 3]> {
        if !is_chained {
            let count = usize::from(self.number(at)?).checked_sub(skipped)?;
            return Some([Vec::new(), self.numbers(at + 4, count)?, Vec::new()]);
        }
        let before = self.list(at)?;
        let at = at + 2 + 2 * before.len();
        let count = usize::from(self.number(at)?).checked_sub(skipped)?;
        let own = self.numbers(at + 2, count)?;
        Some([before, own, self.list(at + 2 + 2 * count)?])
    }

    fn context_may_apply(self, is_chained: bool, glyphs: &GlyphSet) -> Option<bool> {
        let format = self.number(0)?;
        if format == 3 {
            for offset in self
                .before_within_and_after(2, is_chained, 0)?
                .into_iter()
                .flatten()
            {
                let covered = self.from(usize::from(offset))?.covered()?;
                if !glyphs.has_any(covered) {
                    return Some(false);
                }
            }
            return Some(true);
        }
        let first = self.table(2)?.covered()?;
        if !glyphs.has_any(first.iter().copied()) {
            return Some(false);
        }
        let (sets_at, classes) = match (format, is_chained) {
            (1, _) => (4, None),
            (2, false) => (6, Some([4; 3])),
            (2, true) => (10, Some([4, 6, 8])),
            _ => return None,
        };
        let classes = match classes {
            Some([before, own, after]) => Some([
                self.classes(before, glyphs)?,
                self.classes(own, glyphs)?,
                self.classes(after, glyphs)?,
            ]),
            None => None,
        };
        let is_there = |part: usize, value: u16| match &classes {
            Some(classes) => classes[part].contains(&value),
            None => glyphs.has(value),
        };
        for (index, set) in self.tables(sets_at)? {
            let start = match classes {
                Some(_) => u16::try_from(index).ok()?,
                None => *first.get(index)?,
            };
            if !is_there(1, start) {
                continue;
            }
            for (_, rule) in set.tables(0)? {
                let parts = rule.before_within_and_after(0, is_chained, 1)?;
                let mut parts = parts.iter().enumerate();
                if parts.all(|(part, values)| values.iter().all(|value| is_there(part, *value))) {
                    return Some(true);
                }
            }
        }
        Some(false)
    }
}

impl Lookup<'_> {
    pub(super) fn may_touch(&self, glyphs: &GlyphSet) -> bool {
        self.touches(glyphs) != Some(false)
    }

    fn touches(&self, glyphs: &GlyphSet) -> Option<bool> {
        for table in &self.subtables {
            let touches = match self.kind {
                RuleKind::Context => table.context_may_apply(false, glyphs)?,
                RuleKind::ChainedContext => table.context_may_apply(true, glyphs)?,
                _ => glyphs.has_any(table.table(2)?.covered()?),
            };
            if touches {
                return Some(true);
            }
        }
        Some(false)
    }

    pub(super) fn starts_of_ligatures(&self) -> Option<Vec<[u16; 2]>> {
        let mut starts = Vec::new();
        for table in &self.subtables {
            let first = table.table(2)?.covered()?;
            for (index, set) in table.tables(4)? {
                for (_, ligature) in set.tables(0)? {
                    if ligature.number(2)? < 2 {
                        return None;
                    }
                    starts.push([*first.get(index)?, ligature.number(4)?]);
                }
            }
        }
        Some(starts)
    }

    // A rule that also moves the second of a pair does not go on from there.
    pub(super) fn moves_first_of_neighbors(&self) -> Option<bool> {
        let mut moves_first = !self.ignores_letters;
        for table in &self.subtables {
            let is_known = matches!(table.number(0)?, 1 | 2);
            moves_first &= is_known && table.number(6)? == 0;
        }
        Some(moves_first)
    }
}

#[cfg(test)]
mod tests;
