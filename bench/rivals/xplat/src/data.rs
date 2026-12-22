//! What each scenario shows, made up from a seed as the suite says, and its fingerprint.

use std::fmt::{self, Write};

/// The words every text is made of, empty when the suite was not there to read them from.
const WORDS: &[&str] = include!(concat!(env!("OUT_DIR"), "/words.rs"));
/// Colors the palettes have.
pub(crate) const COLORS: usize = 8;

/// A node of a tree with three children under each but the last.
pub(crate) struct Node {
    pub id: u32,
    pub depth: u32,
    pub color: usize,
    pub children: Vec<Node>,
}

pub(crate) struct Tile {
    pub id: usize,
    pub title: String,
    pub subtitle: String,
    pub color: usize,
}

pub(crate) struct Stat {
    pub label: String,
    pub value: String,
    pub delta: String,
    pub is_up: bool,
    pub bars: Vec<u32>,
}

pub(crate) struct TableRow {
    pub name: String,
    pub cells: [String; 3],
    pub color: usize,
}

pub(crate) struct Paragraph {
    pub size: usize,
    pub is_bold: bool,
    pub is_spaced: bool,
    pub is_clamped: bool,
    pub text: String,
}

pub(crate) struct Card {
    pub variant: usize,
    pub title: String,
    pub body: String,
    pub chips: [String; 3],
    pub colors: [usize; 2],
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Look {
    Row,
    Media,
    Card,
}

pub(crate) struct Item {
    pub look: Look,
    pub title: String,
    pub subtitle: String,
    pub body: String,
    pub badges: Vec<String>,
    pub meta: String,
    pub color: usize,
}

pub(crate) enum Data {
    Chain {
        depth: usize,
    },
    Tree(Node),
    Tiles {
        tiles: Vec<Tile>,
        more: Vec<Tile>,
    },
    Dashboard {
        nav: Vec<String>,
        stats: Vec<Stat>,
        rows: Vec<TableRow>,
    },
    Texts(Vec<Paragraph>),
    Cards(Vec<Card>),
    List(Vec<Item>),
}

pub(crate) const TITLE: &str = "Layout dashboard";
pub(crate) const PILLS: [&str; 3] = ["Today", "Week", "Month"];
pub(crate) const COLUMNS: [&str; 4] = ["Name", "Count", "Share", "Status"];
const STATES: [&str; 4] = ["Active", "Paused", "Draft", "Done"];
const LEVELS: [u32; 3] = [5, 6, 7];
const MORE_TILES: usize = 100;

/// The 32-bit FNV-1a hash of what is written to it.
struct Fingerprint(u32);

impl Fingerprint {
    const EMPTY: Self = Self(0x811c_9dc5);
}

impl Write for Fingerprint {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        for byte in text.bytes() {
            self.0 = (self.0 ^ u32::from(byte)).wrapping_mul(0x0100_0193);
        }
        Ok(())
    }
}

/// The generator of the suite, mulberry32, which every app draws the same numbers from.
struct Random(u32);

impl Random {
    fn of(fixture: &str, size: char) -> Self {
        let mut seed = Fingerprint::EMPTY;
        let _ = write!(seed, "{fixture}:{size}");
        Self(seed.0)
    }

    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x6d2b_79f5);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 15)).wrapping_mul(mixed | 1);
        mixed ^= mixed.wrapping_add((mixed ^ (mixed >> 7)).wrapping_mul(mixed | 61));
        f64::from(mixed ^ (mixed >> 14)) / 4_294_967_296.0
    }

    fn between(&mut self, least: u32, most: u32) -> u32 {
        least + (self.next() * f64::from(most - least + 1)) as u32
    }

    fn pick<'a>(&mut self, from: &[&'a str]) -> &'a str {
        let at = (self.next() * from.len() as f64) as usize;
        from.get(at).copied().unwrap_or_default()
    }

    fn color(&mut self) -> usize {
        self.between(0, COLORS as u32 - 1) as usize
    }

    fn words(&mut self, count: u32) -> String {
        let words: Vec<_> = (0..count).map(|_| self.pick(WORDS)).collect();
        words.join(" ")
    }

    fn title(&mut self, least: u32, most: u32) -> String {
        let count = self.between(least, most);
        let mut title = self.words(count);
        if let Some(first) = title.get_mut(..1) {
            first.make_ascii_uppercase();
        }
        title
    }

    fn sentence(&mut self, least: u32, most: u32) -> String {
        self.title(least, most) + "."
    }

    fn paragraph(&mut self, least: u32, most: u32) -> String {
        let total = self.between(least, most);
        let mut sentences = Vec::new();
        let mut count = 0;
        while count < total {
            let length = self.between(4, 12).min(total - count);
            sentences.push(self.sentence(length, length));
            count += length;
        }
        sentences.join(" ")
    }

    fn tile(&mut self, id: usize) -> Tile {
        Tile {
            id,
            title: self.title(1, 2),
            subtitle: self.words(2),
            color: id % COLORS,
        }
    }

    fn stat(&mut self) -> Stat {
        let is_up = self.next() < 0.6;
        let bars = (0..7).map(|_| self.between(4, 40)).collect();
        let label = self.title(1, 3);
        let value = format!("{}.{}k", self.between(1, 999), self.between(0, 9));
        let sign = if is_up { '+' } else { '-' };
        Stat {
            label,
            value,
            delta: format!("{sign}{}%", self.between(1, 40)),
            is_up,
            bars,
        }
    }

    fn table_row(&mut self, id: usize) -> TableRow {
        TableRow {
            name: self.title(2, 3),
            cells: [
                self.between(1, 9_999).to_string(),
                format!("{}%", self.between(0, 100)),
                self.pick(&STATES).to_owned(),
            ],
            color: id % COLORS,
        }
    }

    fn text(&mut self, id: usize) -> Paragraph {
        Paragraph {
            size: self.between(0, 3) as usize,
            is_bold: self.next() < 0.25,
            is_spaced: self.next() < 0.3,
            is_clamped: id % 5 == 4,
            text: self.paragraph(20, 80),
        }
    }

    fn card(&mut self, id: usize) -> Card {
        Card {
            variant: id % 6,
            title: self.title(2, 4),
            body: self.sentence(10, 24),
            chips: std::array::from_fn(|_| self.title(1, 1)),
            colors: [self.color(), self.color()],
        }
    }

    fn item(&mut self, id: usize) -> Item {
        let look = match self.next() {
            part if part < 0.5 => Look::Row,
            part if part < 0.8 => Look::Media,
            _ => Look::Card,
        };
        let badges = match look {
            Look::Row => 0,
            Look::Media | Look::Card => self.between(1, 3),
        };
        let badges = (0..badges).map(|_| self.title(1, 1)).collect();
        let title = self.title(2, 5);
        let words = self.between(3, 8);
        Item {
            look,
            title,
            subtitle: self.words(words),
            body: match look {
                Look::Card => self.paragraph(15, 40),
                Look::Row | Look::Media => String::new(),
            },
            badges,
            meta: format!("{}m", self.between(1, 59)),
            color: id % COLORS,
        }
    }
}

fn tree(depth: u32, last: u32, next: &mut u32) -> Node {
    let id = *next;
    *next += 1;
    let is_leaf = depth == last;
    let color = if is_leaf { id } else { depth };
    let children = if is_leaf { 0 } else { 3 };
    Node {
        id,
        depth,
        color: color as usize % COLORS,
        children: (0..children).map(|_| tree(depth + 1, last, next)).collect(),
    }
}

impl Data {
    /// What the suite shows in one of its fixtures at a size, or `None` for a name it does not have.
    pub(crate) fn of(fixture: &str, size: char) -> Option<Self> {
        let at = ['S', 'M', 'L'].iter().position(|known| *known == size)?;
        let random = &mut Random::of(fixture, size);
        Some(match fixture {
            "nested-chain" => Self::Chain {
                depth: [32, 64, 128][at],
            },
            "tree-fanout" => Self::Tree(tree(0, LEVELS[at], &mut 0)),
            "flex-wrap-tiles" => {
                let count = [250, 1_000, 2_500][at];
                Self::Tiles {
                    tiles: (0..count).map(|id| random.tile(id)).collect(),
                    more: (count..count + MORE_TILES)
                        .map(|id| random.tile(id))
                        .collect(),
                }
            }
            "grid-dashboard" => Self::Dashboard {
                nav: (0..[8, 12, 16][at]).map(|_| random.title(1, 2)).collect(),
                stats: (0..[8, 16, 32][at]).map(|_| random.stat()).collect(),
                rows: (0..[20, 100, 300][at])
                    .map(|id| random.table_row(id))
                    .collect(),
            },
            "text-flow" => Self::Texts((0..[50, 200, 600][at]).map(|id| random.text(id)).collect()),
            "styled-cards" => {
                Self::Cards((0..[30, 120, 400][at]).map(|id| random.card(id)).collect())
            }
            "scroll-plain" => {
                Self::Cards((0..[100, 300, 600][at]).map(|id| random.card(id)).collect())
            }
            "list-scroll" => Self::List(
                (0..[500, 2_000, 5_000][at])
                    .map(|id| random.item(id))
                    .collect(),
            ),
            _ => return None,
        })
    }

    /// The hash of the data as JSON, which has to be the one every other app has.
    pub(crate) fn fingerprint(&self) -> String {
        let mut hash = Fingerprint::EMPTY;
        let _ = self.write(&mut hash);
        format!("{:08x}", hash.0)
    }

    fn write(&self, out: &mut impl Write) -> fmt::Result {
        match self {
            Self::Chain { depth } => {
                write!(out, r#"{{"depth":{depth},"label":"depth {depth}"}}"#)
            }
            Self::Tree(root) => {
                out.write_str(r#"{"root":"#)?;
                let (nodes, leaves) = root.write(out)?;
                write!(out, r#","nodeCount":{nodes},"leafCount":{leaves}}}"#)
            }
            Self::Tiles { tiles, more } => {
                out.write_str(r#"{"tiles":"#)?;
                array(out, tiles, |out, tile| tile.write(out))?;
                out.write_str(r#","insert":"#)?;
                array(out, more, |out, tile| tile.write(out))?;
                out.write_char('}')
            }
            Self::Dashboard { nav, stats, rows } => dashboard(out, nav, stats, rows),
            Self::Texts(texts) => {
                out.write_str(r#"{"paragraphs":"#)?;
                let mut id = 0..;
                array(out, texts, |out, text| {
                    text.write(out, id.next().unwrap_or(0))
                })?;
                out.write_char('}')
            }
            Self::Cards(cards) => {
                out.write_str(r#"{"cards":"#)?;
                let mut id = 0..;
                array(out, cards, |out, card| {
                    card.write(out, id.next().unwrap_or(0))
                })?;
                out.write_char('}')
            }
            Self::List(items) => {
                out.write_str(r#"{"items":"#)?;
                let mut id = 0..;
                array(out, items, |out, item| {
                    item.write(out, id.next().unwrap_or(0))
                })?;
                out.write_char('}')
            }
        }
    }
}

/// Writes a JSON array of what `each` writes of every item.
fn array<W: Write, T>(
    out: &mut W,
    items: &[T],
    mut each: impl FnMut(&mut W, &T) -> fmt::Result,
) -> fmt::Result {
    out.write_char('[')?;
    for (at, item) in items.iter().enumerate() {
        if at > 0 {
            out.write_char(',')?;
        }
        each(out, item)?;
    }
    out.write_char(']')
}

/// Writes strings with nothing to escape in them, as all of the suite's are.
fn strings<W: Write>(out: &mut W, items: &[impl fmt::Display]) -> fmt::Result {
    array(out, items, |out, item| write!(out, r#""{item}""#))
}

fn dashboard(
    out: &mut impl Write,
    nav: &[String],
    stats: &[Stat],
    rows: &[TableRow],
) -> fmt::Result {
    write!(out, r#"{{"title":"{TITLE}","pills":"#)?;
    strings(out, &PILLS)?;
    out.write_str(r#","nav":"#)?;
    let mut id = 0..;
    array(out, nav, |out, label| {
        let id: usize = id.next().unwrap_or(0);
        let is_active = id == 0;
        write!(
            out,
            r#"{{"id":{id},"label":"{label}","active":{is_active}}}"#
        )
    })?;
    out.write_str(r#","stats":"#)?;
    let mut id = 0..;
    array(out, stats, |out, stat| {
        let id: usize = id.next().unwrap_or(0);
        let Stat {
            label,
            value,
            delta,
            is_up,
            bars,
        } = stat;
        write!(out, r#"{{"id":{id},"label":"{label}","value":"{value}","#)?;
        write!(out, r#""delta":"{delta}","up":{is_up},"bars":"#)?;
        array(out, bars, |out, bar| write!(out, "{bar}"))?;
        out.write_char('}')
    })?;
    out.write_str(r#","columns":"#)?;
    strings(out, &COLUMNS)?;
    out.write_str(r#","rows":"#)?;
    let mut id = 0..;
    array(out, rows, |out, row| {
        let id: usize = id.next().unwrap_or(0);
        write!(out, r#"{{"id":{id},"name":"{}","cells":"#, row.name)?;
        strings(out, &row.cells)?;
        write!(out, r#","color":{}}}"#, row.color)
    })?;
    out.write_char('}')
}

impl Node {
    /// Writes the node, and returns how many nodes and how many leaves there are from it down.
    fn write<W: Write>(&self, out: &mut W) -> Result<(u32, u32), fmt::Error> {
        let Self {
            id, depth, color, ..
        } = self;
        let way = if self.is_row() { "row" } else { "column" };
        write!(
            out,
            r#"{{"id":{id},"depth":{depth},"dir":"{way}","color":{color},"#
        )?;
        out.write_str(r#""children":"#)?;
        let (mut nodes, mut leaves) = (1, u32::from(self.children.is_empty()));
        array(out, &self.children, |out, child| {
            let under = child.write(out)?;
            (nodes, leaves) = (nodes + under.0, leaves + under.1);
            Ok(())
        })?;
        out.write_char('}')?;
        Ok((nodes, leaves))
    }

    pub(crate) fn is_row(&self) -> bool {
        self.depth.is_multiple_of(2)
    }
}

impl Tile {
    fn write(&self, out: &mut impl Write) -> fmt::Result {
        let Self {
            id,
            title,
            subtitle,
            color,
        } = self;
        write!(
            out,
            r#"{{"id":{id},"title":"{title}","subtitle":"{subtitle}","color":{color}}}"#
        )
    }
}

impl Paragraph {
    fn write(&self, out: &mut impl Write, id: usize) -> fmt::Result {
        let Self {
            size,
            is_bold,
            is_clamped,
            text,
            ..
        } = self;
        let spacing = if self.is_spaced { "0.5" } else { "0" };
        write!(
            out,
            r#"{{"id":{id},"size":{size},"bold":{is_bold},"spacing":{spacing},"#
        )?;
        write!(out, r#""clamp":{is_clamped},"text":"{text}"}}"#)
    }
}

impl Card {
    fn write(&self, out: &mut impl Write, id: usize) -> fmt::Result {
        let Self {
            variant,
            title,
            body,
            colors: [color, other],
            ..
        } = self;
        write!(
            out,
            r#"{{"id":{id},"variant":{variant},"title":"{title}","body":"{body}","#
        )?;
        out.write_str(r#""chips":"#)?;
        strings(out, &self.chips)?;
        write!(out, r#","color":{color},"color2":{other}}}"#)
    }
}

impl Item {
    fn write(&self, out: &mut impl Write, id: usize) -> fmt::Result {
        let Self {
            title,
            subtitle,
            body,
            meta,
            color,
            ..
        } = self;
        let look = match self.look {
            Look::Row => 'a',
            Look::Media => 'b',
            Look::Card => 'c',
        };
        write!(out, r#"{{"id":{id},"type":"{look}","title":"{title}","#)?;
        write!(out, r#""subtitle":"{subtitle}","body":"{body}","badges":"#)?;
        strings(out, &self.badges)?;
        write!(out, r#","meta":"{meta}","color":{color}}}"#)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The hashes the suite publishes for small, medium and large.
    const HASHES: &[(&str, [&str; 3])] = &[
        ("nested-chain", ["23a2666d", "ef595819", "27a1fe6d"]),
        ("tree-fanout", ["633cc86c", "9b5e5f28", "43ff134a"]),
        ("flex-wrap-tiles", ["2f65bf41", "5ce6932e", "9ff6202a"]),
        ("grid-dashboard", ["7e8c6cab", "8246ae09", "216d8d54"]),
        ("text-flow", ["e7f47d7d", "afa7fabb", "0387efaf"]),
        ("styled-cards", ["41e70f23", "a8f8912e", "571471e1"]),
        ("list-scroll", ["652f4bd7", "faed7450", "e2435516"]),
        ("scroll-plain", ["84a04ce8", "1a07adb5", "80b18e49"]),
    ];

    #[test]
    fn data_is_what_every_other_app_shows() {
        for (fixture, hashes) in HASHES {
            let is_worded = !matches!(*fixture, "nested-chain" | "tree-fanout");
            if WORDS.is_empty() && is_worded {
                continue;
            }
            for (size, hash) in ['S', 'M', 'L'].into_iter().zip(hashes) {
                let data = Data::of(fixture, size).expect("a fixture of the suite");
                assert_eq!(data.fingerprint(), *hash, "{fixture} {size}");
            }
        }
    }
}
