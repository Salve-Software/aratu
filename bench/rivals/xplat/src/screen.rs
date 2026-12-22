//! The suite's scenarios as elements, each the way its specification draws it.

use std::f32::consts::PI;
use std::rc::Rc;

use aratu_ui::{
    Align, Corners, Element, Gradient, Insets, IntoProp, Rgba, Shadow, Signal, column,
    measured_list, row, safe_area, scroll, signal, text,
};

use crate::data::{
    COLUMNS, Card, Data, Item, Look, Node, PILLS, Paragraph, Stat, TITLE, TableRow, Tile,
};

pub(crate) const BACKGROUND: Rgba = Rgba::hex(0xf5f6fa);
const SURFACE: Rgba = Rgba::WHITE;
const LINE: Rgba = Rgba::hex(0xd0d4e0);
const INK: Rgba = Rgba::hex(0x1f2330);
const MUTED: Rgba = Rgba::hex(0x6b7185);
const ACCENT: Rgba = Rgba::hex(0x3b5bdb);
const POSITIVE: Rgba = Rgba::hex(0x2f9e44);
const NEGATIVE: Rgba = Rgba::hex(0xe03131);
const DEEP: [Rgba; 8] = [
    Rgba::hex(0xe03131),
    Rgba::hex(0xf08c00),
    Rgba::hex(0x2f9e44),
    Rgba::hex(0x1098ad),
    Rgba::hex(0x1c7ed6),
    Rgba::hex(0x7048e8),
    Rgba::hex(0xc2255c),
    Rgba::hex(0x5c940d),
];
const LIGHT: [Rgba; 8] = [
    Rgba::hex(0xffe3e3),
    Rgba::hex(0xfff3bf),
    Rgba::hex(0xd3f9d8),
    Rgba::hex(0xc5f6fa),
    Rgba::hex(0xd0ebff),
    Rgba::hex(0xe5dbff),
    Rgba::hex(0xffdeeb),
    Rgba::hex(0xe9fac8),
];
const TEXT_SIZES: [f32; 4] = [12.0, 14.0, 16.0, 20.0];
const PILL: f32 = 999.0;
/// How tall most items of the list are.
const ITEM: f32 = 80.0;

/// A scenario on the screen; two with other numbers are other screens.
pub(crate) struct Shown {
    pub scenario: String,
    pub data: Rc<Data>,
    pub number: u32,
}

impl PartialEq for Shown {
    fn eq(&self, other: &Self) -> bool {
        self.number == other.number
    }
}

/// What the driver changes on the screen.
#[derive(Clone, Copy)]
pub(crate) struct Board {
    pub shown: Signal<Option<Rc<Shown>>>,
    pub is_changed: Signal<bool>,
    pub status: Signal<String>,
}

impl Board {
    pub(crate) fn new() -> Self {
        Self {
            shown: signal(None),
            is_changed: signal(false),
            status: signal("aratu · ready".to_owned()),
        }
    }
}

const fn edges(top: f32, right: f32, bottom: f32, left: f32) -> Insets {
    Insets {
        top,
        right,
        bottom,
        left,
    }
}

const fn sides(vertical: f32, horizontal: f32) -> Insets {
    edges(vertical, horizontal, vertical, horizontal)
}

fn words<Kind>(content: impl IntoProp<String, Kind>, size: f32, color: Rgba) -> Element {
    let line_height = (size * 1.4).round();
    let content = text(content).font_size(size);
    content.line_height(line_height).color(color)
}

fn chain(depth: usize) -> Element {
    let label = words(format!("depth {depth}"), 12.0, INK).padding(4.0);
    (0..depth).rev().fold(label, |inside, level| {
        column()
            .padding_edges(edges(1.0, 0.0, 1.0, 2.0))
            .border_edges(edges(0.0, 0.0, 0.0, 1.0), DEEP[level % DEEP.len()])
            .background(LIGHT[level % LIGHT.len()])
            .child(inside)
    })
}

/// A node with all that is under it, which `restyled` changes the padding and border of.
fn branch(node: &Node, in_row: bool, restyled: Option<Signal<bool>>) -> Element {
    let color = DEEP[node.color];
    let element = match (node.children.is_empty(), node.is_row()) {
        (true, _) => row().height(12.0).background(color),
        (false, true) => row(),
        (false, false) => column(),
    };
    let element = match (node.children.is_empty(), restyled) {
        (true, _) => element,
        (false, None) => element.padding(2.0).border(1.0, color),
        (false, Some(restyled)) => element
            .padding(move || if restyled.get() { 4.0 } else { 2.0 })
            .border(1.0, move || if restyled.get() { ACCENT } else { color }),
    };
    let element = match node.children.is_empty() {
        true => element,
        false => {
            let under = node.children.iter();
            let under = under.map(|child| branch(child, node.is_row(), restyled));
            element.background(LIGHT[node.color]).children(under)
        }
    };
    if in_row { element.flex(1.0) } else { element }
}

fn tile(tile: &Tile) -> Element {
    column()
        .width(88.0)
        .padding(8.0)
        .radius(8.0)
        .background(LIGHT[tile.color])
        .child(words(tile.title.as_str(), 14.0, INK).bold())
        .child(words(tile.subtitle.as_str(), 12.0, MUTED))
}

fn tiles() -> Element {
    row().wrap().padding(8.0).gap(8.0)
}

/// The tiles with a hundred more before them while `is_more`.
fn growing_tiles(shown: &Rc<Shown>, is_more: Signal<bool>) -> Element {
    let data = Rc::clone(&shown.data);
    let Data::Tiles { tiles: some, more } = &*shown.data else {
        return tiles();
    };
    let (some, more) = (some.len(), more.len());
    let order = move || match is_more.get() {
        true => (some..some + more).chain(0..some).collect(),
        false => (0..some).collect::<Vec<_>>(),
    };
    let of = move |at: usize| match &*data {
        Data::Tiles { tiles, more } => tile(tiles.get(at).unwrap_or_else(|| &more[at - some])),
        _ => row(),
    };
    tiles().each(order, |at| *at, of)
}

fn stat(stat: &Stat) -> Element {
    let trend = if stat.is_up { POSITIVE } else { NEGATIVE };
    let bar = |height: &u32| {
        let bar = row().height(*height as f32).radius(2.0);
        bar.background(ACCENT).flex(1.0)
    };
    column()
        .padding(9.0)
        .radius(8.0)
        .border(1.0, LINE)
        .background(SURFACE)
        .child(words(stat.label.as_str(), 12.0, MUTED))
        .child(words(stat.value.as_str(), 20.0, INK).bold())
        .child(words(stat.delta.as_str(), 12.0, trend))
        .child(
            row()
                .height(44.0)
                .padding_edges(edges(4.0, 1.0, 0.0, 1.0))
                .gap(2.0)
                .align(Align::End)
                .children(stat.bars.iter().map(bar)),
        )
}

fn table_row(first: Element, rest: impl Iterator<Item = Element>) -> Element {
    row()
        .align(Align::Center)
        .padding_edges(edges(6.0, 0.0, 7.0, 0.0))
        .border_edges(edges(0.0, 0.0, 1.0, 0.0), LINE)
        .child(first.flex(2.0))
        .children(rest.map(|cell| cell.flex(1.0)))
}

fn dashboard(nav: &[String], stats: &[Stat], rows: &[TableRow]) -> Element {
    let pill = |label: &str| {
        let pill = words(label, 12.0, INK).padding_edges(sides(4.0, 8.0));
        pill.radius(PILL).background(BACKGROUND)
    };
    let header = row()
        .height(56.0)
        .align(Align::Center)
        .padding_edges(edges(0.0, 12.0, 1.0, 12.0))
        .gap(4.0)
        .background(SURFACE)
        .border_edges(edges(0.0, 0.0, 1.0, 0.0), LINE)
        .child(words(TITLE, 16.0, INK).bold().flex(1.0))
        .children(PILLS.map(pill));
    let entry = |(at, label): (usize, &String)| {
        let entry = |color| words(label.as_str(), 12.0, color).padding_edges(sides(8.0, 12.0));
        match at {
            0 => entry(ACCENT).bold().background(LIGHT[4]),
            _ => entry(MUTED),
        }
    };
    let nav = column()
        .width(96.0)
        .padding_edges(edges(8.0, 1.0, 8.0, 0.0))
        .background(SURFACE)
        .border_edges(edges(0.0, 1.0, 0.0, 0.0), LINE)
        .children(nav.iter().enumerate().map(entry));
    let pairs = stats.chunks(2).map(|pair| {
        let pair = pair.iter().map(|one| stat(one).flex(1.0));
        row().gap(8.0).children(pair)
    });
    let stats = column().padding(8.0).gap(8.0).children(pairs);
    let [first, rest @ ..] = COLUMNS;
    let titled = |label: &str| words(label, 12.0, INK).bold();
    let entry = |row_of: &TableRow| {
        let dot = row().size(8.0, 8.0).radius(4.0);
        let name = row().align(Align::Center).gap(6.0);
        let name = name
            .child(dot.background(DEEP[row_of.color]))
            .child(words(row_of.name.as_str(), 12.0, INK).shrink(1.0));
        let cells = row_of.cells.iter();
        table_row(name, cells.map(|cell| words(cell.as_str(), 12.0, INK)))
    };
    let table = column()
        .padding_edges(sides(4.0, 8.0))
        .child(table_row(titled(first), rest.into_iter().map(titled)))
        .children(rows.iter().map(entry));
    let body = column().flex(1.0).child(stats).child(table);
    column().child(header).child(row().child(nav).child(body))
}

fn paragraph(paragraph: &Paragraph) -> Element {
    let mut element = words(paragraph.text.as_str(), TEXT_SIZES[paragraph.size], INK);
    if paragraph.is_bold {
        element = element.bold();
    }
    if paragraph.is_spaced {
        element = element.letter_spacing(0.5);
    }
    if paragraph.is_clamped {
        element = element.max_lines(2);
    }
    element
}

fn card(card: &Card) -> Element {
    let [color, other] = card.colors.map(|color| DEEP[color]);
    let light = LIGHT[card.colors[0]];
    let (ink, muted) = match card.variant {
        2 => (Rgba::WHITE, Rgba::WHITE),
        _ => (INK, MUTED),
    };
    let chip = |label: &String| {
        let chip = words(label.as_str(), 12.0, INK).padding_edges(sides(2.0, 8.0));
        chip.radius(PILL).background(light)
    };
    let body = words(card.body.as_str(), 14.0, muted).padding_edges(edges(4.0, 0.0, 0.0, 0.0));
    let chips = row().padding_edges(edges(8.0, 0.0, 0.0, 0.0)).gap(4.0);
    let inner = column()
        .padding(12.0)
        .child(words(card.title.as_str(), 16.0, ink).bold())
        .child(body)
        .child(chips.children(card.chips.iter().map(chip)));
    let outer = column().background(SURFACE);
    match card.variant {
        0 => {
            let shadow = Shadow {
                color: Rgba::new(0, 0, 0, 51),
                blur: 6.0,
                offset: [0.0, 2.0],
                spread: 0.0,
            };
            outer.radius(12.0).shadow(shadow).child(inner)
        }
        1 => outer
            .radius(16.0)
            .corners(Corners::TOP_LEFT | Corners::BOTTOM_RIGHT)
            .border(2.0, color)
            .padding(2.0)
            .child(inner),
        2 => {
            let gradient = Gradient {
                from: color,
                to: other,
                radians: PI * 0.75,
            };
            outer.radius(8.0).gradient(gradient).child(inner)
        }
        3 => outer
            .padding_edges(edges(4.0, 1.0, 1.0, 1.0))
            .border_edges(edges(0.0, 1.0, 1.0, 1.0), LINE)
            .border_edges(edges(4.0, 0.0, 0.0, 0.0), color)
            .child(inner),
        4 => outer
            .radius(8.0)
            .border(1.0, LINE)
            .padding(1.0)
            .opacity(0.85)
            .rotation(-PI / 180.0)
            .scale(0.98)
            .child(inner),
        _ => {
            let band = row().height(24.0).background(color);
            let band = band.radius(12.0).corners(Corners::TOP);
            outer.radius(12.0).child(band).child(inner)
        }
    }
}

/// A row of the list, which goes from one item to another as the list scrolls.
#[derive(Clone)]
struct Entry {
    shown: Rc<Shown>,
    index: Signal<usize>,
}

impl Entry {
    /// Something of the item the row shows now.
    fn of<T: 'static>(&self, get: fn(&Item) -> T) -> impl Fn() -> T + 'static {
        let Self { shown, index } = self.clone();
        move || match &*shown.data {
            Data::List(items) => get(&items[index.get()]),
            _ => unreachable!("rows are for a list"),
        }
    }
}

/// The part of an item every look has: something round or square, two texts, and a third.
fn item_head(entry: &Entry, [face, radius]: [f32; 2], badges: Option<Element>) -> Element {
    let titles = column()
        .flex(1.0)
        .child(words(entry.of(|item| item.title.clone()), 14.0, INK).bold())
        .child(words(entry.of(|item| item.subtitle.clone()), 12.0, MUTED))
        .children(badges);
    let face = row().size(face, face).radius(radius);
    row()
        .align(Align::Center)
        .child(face.background(entry.of(|item| DEEP[item.color])))
        .child(titles.padding_edges(edges(0.0, 8.0, 0.0, 12.0)))
        .child(words(entry.of(|item| item.meta.clone()), 12.0, MUTED))
}

fn item_badges(entry: &Entry) -> Element {
    let labels = entry.of(|item| {
        let color = item.color;
        let labels = item.badges.iter().enumerate();
        labels
            .map(|(at, label)| (at, label.clone(), color))
            .collect()
    });
    let badges = row().padding_edges(edges(4.0, 0.0, 0.0, 0.0)).gap(4.0);
    badges.each(labels, Clone::clone, |(_, label, color)| {
        let badge = words(label, 10.0, INK).padding_edges(sides(2.0, 6.0));
        badge.radius(4.0).background(LIGHT[color])
    })
}

fn item(entry: &Entry, look: Look) -> Element {
    let flat = |head: Element| {
        head.padding_edges(edges(12.0, 16.0, 13.0, 16.0))
            .background(SURFACE)
            .border_edges(edges(0.0, 0.0, 1.0, 0.0), LINE)
    };
    match look {
        Look::Row => flat(item_head(entry, [32.0, 16.0], None)),
        Look::Media => flat(item_head(entry, [56.0, 8.0], Some(item_badges(entry)))),
        Look::Card => {
            let body = words(entry.of(|item| item.body.clone()), 14.0, INK);
            let card = column()
                .padding(13.0)
                .radius(12.0)
                .border(1.0, LINE)
                .background(SURFACE)
                .child(item_head(entry, [32.0, 16.0], None))
                .child(body.padding_edges(edges(8.0, 0.0, 0.0, 0.0)))
                .child(item_badges(entry));
            column().padding_edges(sides(8.0, 12.0)).child(card)
        }
    }
}

fn items(shown: &Rc<Shown>, count: usize) -> Element {
    let shown = Rc::clone(shown);
    let list = measured_list(count, ITEM, move |index| {
        let shown = Rc::clone(&shown);
        let entry = Entry { shown, index };
        let look = entry.of(|item| item.look);
        let look = move || vec![look()];
        column().each(look, |look| *look, move |look| item(&entry, look))
    });
    list.grow(1.0)
}

/// The scenario with the sentinel under it, all of it there from the start.
fn whole(shown: &Rc<Shown>, is_changed: Signal<bool>) -> Element {
    let root = match (&*shown.data, shown.scenario.as_str()) {
        (Data::Chain { depth }, _) => chain(*depth),
        (Data::Tree(root), "relayout-style") => branch(root, false, Some(is_changed)),
        (Data::Tree(root), "relayout-resize") => {
            let part = move || if is_changed.get() { 0.8 } else { 1.0 };
            let frame = column().width_fraction(part);
            frame.child(branch(root, false, None))
        }
        (Data::Tree(root), _) => branch(root, false, None),
        (Data::Tiles { .. }, "insert-remove") => growing_tiles(shown, is_changed),
        (Data::Tiles { tiles: some, .. }, _) => tiles().children(some.iter().map(tile)),
        (Data::Dashboard { nav, stats, rows }, _) => dashboard(nav, stats, rows),
        (Data::Texts(texts), _) => column()
            .padding_edges(edges(12.0, 12.0, 20.0, 12.0))
            .gap(8.0)
            .children(texts.iter().map(paragraph)),
        (Data::Cards(cards), _) => {
            let all = column().padding(12.0).gap(16.0);
            all.children(cards.iter().map(card))
        }
        (Data::List(_), _) => row(),
    };
    let sentinel = row().height(1.0).background(BACKGROUND);
    scroll().grow(1.0).child(root).child(sentinel)
}

pub(crate) fn screen(board: Board) -> Element {
    let status = words(move || board.status.get(), 11.0, MUTED);
    let bar = row().height(24.0).padding_edges(sides(4.0, 8.0));
    column()
        .fill()
        .background(BACKGROUND)
        .padding_edges(safe_area)
        .child(bar.background(SURFACE).child(status))
        .each(
            move || board.shown.get().into_iter().collect(),
            |shown| shown.number,
            move |shown| match &*shown.data {
                Data::List(all) => items(&shown, all.len()),
                _ => whole(&shown, board.is_changed),
            },
        )
}
