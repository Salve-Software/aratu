//! Generated names, and the search among them.

use std::ops::Range;

const COUNT: usize = 100_000;

const FIRST: [&str; 26] = [
    "Ana",
    "Bento",
    "Caio",
    "Dalva",
    "Edu",
    "Flora",
    "Gil",
    "Helena",
    "Iara",
    "Joana",
    "Kauê",
    "Lia",
    "Malu",
    "Nilo",
    "Olga",
    "Pedro",
    "Quirino",
    "Rita",
    "Samir",
    "Tainá",
    "Ubirajara",
    "Vera",
    "Wagner",
    "Xavier",
    "Yara",
    "Zeca",
];
const MIDDLE: [&str; 14] = [
    "de", "da", "dos", "Alves", "Braga", "Couto", "Dias", "Esteves", "Farias", "Gomes", "Horta",
    "Ivo", "Jardim", "Klein",
];
const LAST: [&str; 19] = [
    "Lima",
    "Mangueira",
    "Nunes",
    "Ostra",
    "Pinto",
    "Queiroz",
    "Ramos",
    "Siri",
    "Tavares",
    "Uchoa",
    "Vieira",
    "Werneck",
    "Ximenes",
    "Yamada",
    "Zanetti",
    "Aratu",
    "Baiacu",
    "Caranguejo",
    "Guaiamum",
];

// The names share one allocation, and so do their lowercase copies.
#[derive(PartialEq)]
pub(crate) struct Names {
    text: String,
    lowercase: String,
    ranges: Vec<Range<usize>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Matches {
    pub(crate) query: String,
    pub(crate) indices: Vec<u32>,
}

impl Names {
    pub(crate) fn generate() -> Self {
        let mut text = String::new();
        let mut ranges = Vec::with_capacity(COUNT);
        let mut random = 0x9e37_79b9_7f4a_7c15_u64;
        for _ in 0..COUNT {
            random ^= random << 13;
            random ^= random >> 7;
            random ^= random << 17;
            let first = FIRST[(random >> 8) as usize % FIRST.len()];
            let middle = MIDDLE[(random >> 24) as usize % MIDDLE.len()];
            let last = LAST[(random >> 40) as usize % LAST.len()];
            let start = text.len();
            for part in [first, " ", middle, " ", last] {
                text.push_str(part);
            }
            ranges.push(start..text.len());
        }
        Self {
            lowercase: text.to_ascii_lowercase(),
            text,
            ranges,
        }
    }

    pub(crate) fn get(&self, index: u32) -> &str {
        let range = self.ranges.get(index as usize);
        range.map_or("", |range| &self.text[range.clone()])
    }

    pub(crate) fn search(&self, query: &str) -> Matches {
        let query = query.trim().to_ascii_lowercase();
        let indices = (0..)
            .zip(&self.ranges)
            .filter(|(_, range)| self.lowercase[(*range).clone()].contains(&query))
            .map(|(index, _)| index)
            .collect();
        Matches { query, indices }
    }
}
