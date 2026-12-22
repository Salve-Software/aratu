//! The scenarios of the suite, built with elements.

use std::f32::consts::PI;
use std::rc::Rc;

use aratu_ui::{
    Align, Corners, Element, Gradient, Insets, IntoProp, Rgba, Shadow, Signal, column,
    measured_list, row, safe_area, scroll, signal, text,
};

use crate::data::{
    COLUMNS, Card, Data, Item, ItemKind, Node, PILLS, Paragraph, Stat, TITLE, TableRow, Tile,
};

pub(crate) const BACKGROUND: Rgba = Rgba::hex(0xf5f6fa);
const SURFACE: Rgba = Rgba::WHITE;
const LINE_COLOR: Rgba = Rgba::hex(0xd0d4e0);
const TEXT_COLOR: Rgba = Rgba::hex(0x1f2330);
const MUTED_COLOR: Rgba = Rgba::hex(0x6b7185);
const ACCENT: Rgba = Rgba::hex(0x3b5bdb);
const POSITIVE: Rgba = Rgba::hex(0x2f9e44);
const NEGATIVE: Rgba = Rgba::hex(0xe03131);
const DARK_COLORS: [Rgba; 8] = [
    Rgba::hex(0xe03131),
    Rgba::hex(0xf08c00),
    Rgba::hex(0x2f9e44),
    Rgba::hex(0x1098ad),
    Rgba::hex(0x1c7ed6),
    Rgba::hex(0x7048e8),
    Rgba::hex(0xc2255c),
    Rgba::hex(0x5c940d),
];
const LIGHT_COLORS: [Rgba; 8] = [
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
const PILL_RADIUS: f32 = 999.0;
const ITEM_HEIGHT: f32 = 80.0;

pub(crate) struct MountedScenario {
    pub name: String,
    pub data: Rc<Data>,
    pub id: u32,
}

impl PartialEq for MountedScenario {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

#[derive(Clone, Copy)]
pub(crate) struct Board {
    pub scenario: Signal<Option<Rc<MountedScenario>>>,
    pub is_changed: Signal<bool>,
    pub status: Signal<String>,
}

impl Board {
    pub(crate) fn new() -> Self {
        Self {
            scenario: signal(None),
            is_changed: signal(false),
            status: signal("aratu · ready".to_owned()),
        }
    }
}

const fn insets(top: f32, right: f32, bottom: f32, left: f32) -> Insets {
    Insets {
        top,
        right,
        bottom,
        left,
    }
}

const fn symmetric(vertical: f32, horizontal: f32) -> Insets {
    insets(vertical, horizontal, vertical, horizontal)
}

fn styled_text<Kind>(content: impl IntoProp<String, Kind>, size: f32, color: Rgba) -> Element {
    let line_height = (size * 1.4).round();
    let content = text(content).font_size(size);
    content.line_height(line_height).color(color)
}

fn nested_chain(depth: usize) -> Element {
    let label = styled_text(format!("depth {depth}"), 12.0, TEXT_COLOR).padding(4.0);
    (0..depth).rev().fold(label, |inside, level| {
        column()
            .padding_edges(insets(1.0, 0.0, 1.0, 2.0))
            .border_edges(
                insets(0.0, 0.0, 0.0, 1.0),
                DARK_COLORS[level % DARK_COLORS.len()],
            )
            .background(LIGHT_COLORS[level % LIGHT_COLORS.len()])
            .child(inside)
    })
}

fn tree_node(node: &Node, in_row: bool, restyled: Option<Signal<bool>>) -> Element {
    let color = DARK_COLORS[node.color];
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
            let under = under.map(|child| tree_node(child, node.is_row(), restyled));
            element.background(LIGHT_COLORS[node.color]).children(under)
        }
    };
    if in_row { element.flex(1.0) } else { element }
}

fn tile(tile: &Tile) -> Element {
    column()
        .width(88.0)
        .padding(8.0)
        .radius(8.0)
        .background(LIGHT_COLORS[tile.color])
        .child(styled_text(tile.title.as_str(), 14.0, TEXT_COLOR).bold())
        .child(styled_text(tile.subtitle.as_str(), 12.0, MUTED_COLOR))
}

fn tiles() -> Element {
    row().wrap().padding(8.0).gap(8.0)
}

fn growing_tiles(scenario: &Rc<MountedScenario>, is_more: Signal<bool>) -> Element {
    let data = Rc::clone(&scenario.data);
    let Data::Tiles {
        tiles: some,
        inserted,
    } = &*scenario.data
    else {
        return tiles();
    };
    let (some, inserted) = (some.len(), inserted.len());
    let order = move || match is_more.get() {
        true => (some..some + inserted).chain(0..some).collect(),
        false => (0..some).collect::<Vec<_>>(),
    };
    let of = move |at: usize| match &*data {
        Data::Tiles { tiles, inserted } => {
            tile(tiles.get(at).unwrap_or_else(|| &inserted[at - some]))
        }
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
        .border(1.0, LINE_COLOR)
        .background(SURFACE)
        .child(styled_text(stat.label.as_str(), 12.0, MUTED_COLOR))
        .child(styled_text(stat.value.as_str(), 20.0, TEXT_COLOR).bold())
        .child(styled_text(stat.delta.as_str(), 12.0, trend))
        .child(
            row()
                .height(44.0)
                .padding_edges(insets(4.0, 1.0, 0.0, 1.0))
                .gap(2.0)
                .align(Align::End)
                .children(stat.bars.iter().map(bar)),
        )
}

fn table_row(first: Element, rest: impl Iterator<Item = Element>) -> Element {
    row()
        .align(Align::Center)
        .padding_edges(insets(6.0, 0.0, 7.0, 0.0))
        .border_edges(insets(0.0, 0.0, 1.0, 0.0), LINE_COLOR)
        .child(first.flex(2.0))
        .children(rest.map(|cell| cell.flex(1.0)))
}

fn dashboard(nav: &[String], stats: &[Stat], rows: &[TableRow]) -> Element {
    let pill = |label: &str| {
        let pill = styled_text(label, 12.0, TEXT_COLOR).padding_edges(symmetric(4.0, 8.0));
        pill.radius(PILL_RADIUS).background(BACKGROUND)
    };
    let header = row()
        .height(56.0)
        .align(Align::Center)
        .padding_edges(insets(0.0, 12.0, 1.0, 12.0))
        .gap(4.0)
        .background(SURFACE)
        .border_edges(insets(0.0, 0.0, 1.0, 0.0), LINE_COLOR)
        .child(styled_text(TITLE, 16.0, TEXT_COLOR).bold().flex(1.0))
        .children(PILLS.map(pill));
    let item_row = |(at, label): (usize, &String)| {
        let item_row =
            |color| styled_text(label.as_str(), 12.0, color).padding_edges(symmetric(8.0, 12.0));
        match at {
            0 => item_row(ACCENT).bold().background(LIGHT_COLORS[4]),
            _ => item_row(MUTED_COLOR),
        }
    };
    let nav = column()
        .width(96.0)
        .padding_edges(insets(8.0, 1.0, 8.0, 0.0))
        .background(SURFACE)
        .border_edges(insets(0.0, 1.0, 0.0, 0.0), LINE_COLOR)
        .children(nav.iter().enumerate().map(item_row));
    let pairs = stats.chunks(2).map(|pair| {
        let pair = pair.iter().map(|one| stat(one).flex(1.0));
        row().gap(8.0).children(pair)
    });
    let stats = column().padding(8.0).gap(8.0).children(pairs);
    let [first, rest @ ..] = COLUMNS;
    let titled = |label: &str| styled_text(label, 12.0, TEXT_COLOR).bold();
    let item_row = |row_of: &TableRow| {
        let dot = row().size(8.0, 8.0).radius(4.0);
        let name = row().align(Align::Center).gap(6.0);
        let name = name
            .child(dot.background(DARK_COLORS[row_of.color]))
            .child(styled_text(row_of.name.as_str(), 12.0, TEXT_COLOR).shrink(1.0));
        let cells = row_of.cells.iter();
        table_row(
            name,
            cells.map(|cell| styled_text(cell.as_str(), 12.0, TEXT_COLOR)),
        )
    };
    let table = column()
        .padding_edges(symmetric(4.0, 8.0))
        .child(table_row(titled(first), rest.into_iter().map(titled)))
        .children(rows.iter().map(item_row));
    let body = column().flex(1.0).child(stats).child(table);
    column().child(header).child(row().child(nav).child(body))
}

fn paragraph(paragraph: &Paragraph) -> Element {
    let mut element = styled_text(
        paragraph.text.as_str(),
        TEXT_SIZES[paragraph.size],
        TEXT_COLOR,
    );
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
    let [color, other] = card.colors.map(|color| DARK_COLORS[color]);
    let light = LIGHT_COLORS[card.colors[0]];
    let (ink, muted) = match card.variant {
        2 => (Rgba::WHITE, Rgba::WHITE),
        _ => (TEXT_COLOR, MUTED_COLOR),
    };
    let chip = |label: &String| {
        let chip = styled_text(label.as_str(), 12.0, TEXT_COLOR).padding_edges(symmetric(2.0, 8.0));
        chip.radius(PILL_RADIUS).background(light)
    };
    let body =
        styled_text(card.body.as_str(), 14.0, muted).padding_edges(insets(4.0, 0.0, 0.0, 0.0));
    let chips = row().padding_edges(insets(8.0, 0.0, 0.0, 0.0)).gap(4.0);
    let inner = column()
        .padding(12.0)
        .child(styled_text(card.title.as_str(), 16.0, ink).bold())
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
            .padding_edges(insets(4.0, 1.0, 1.0, 1.0))
            .border_edges(insets(0.0, 1.0, 1.0, 1.0), LINE_COLOR)
            .border_edges(insets(4.0, 0.0, 0.0, 0.0), color)
            .child(inner),
        4 => outer
            .radius(8.0)
            .border(1.0, LINE_COLOR)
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

#[derive(Clone)]
struct ItemRow {
    scenario: Rc<MountedScenario>,
    index: Signal<usize>,
}

impl ItemRow {
    fn field<T: 'static>(&self, get: fn(&Item) -> T) -> impl Fn() -> T + 'static {
        let Self { scenario, index } = self.clone();
        move || match &*scenario.data {
            Data::List(items) => get(&items[index.get()]),
            _ => unreachable!("rows are for a list"),
        }
    }
}

fn item_head(item_row: &ItemRow, [face, radius]: [f32; 2], badges: Option<Element>) -> Element {
    let titles = column()
        .flex(1.0)
        .child(styled_text(item_row.field(|item| item.title.clone()), 14.0, TEXT_COLOR).bold())
        .child(styled_text(
            item_row.field(|item| item.subtitle.clone()),
            12.0,
            MUTED_COLOR,
        ))
        .children(badges);
    let face = row().size(face, face).radius(radius);
    row()
        .align(Align::Center)
        .child(face.background(item_row.field(|item| DARK_COLORS[item.color])))
        .child(titles.padding_edges(insets(0.0, 8.0, 0.0, 12.0)))
        .child(styled_text(
            item_row.field(|item| item.meta.clone()),
            12.0,
            MUTED_COLOR,
        ))
}

fn item_badges(item_row: &ItemRow) -> Element {
    let labels = item_row.field(|item| {
        let color = item.color;
        let labels = item.badges.iter().enumerate();
        labels
            .map(|(at, label)| (at, label.clone(), color))
            .collect()
    });
    let badges = row().padding_edges(insets(4.0, 0.0, 0.0, 0.0)).gap(4.0);
    badges.each(labels, Clone::clone, |(_, label, color)| {
        let badge = styled_text(label, 10.0, TEXT_COLOR).padding_edges(symmetric(2.0, 6.0));
        badge.radius(4.0).background(LIGHT_COLORS[color])
    })
}

fn item(item_row: &ItemRow, kind: ItemKind) -> Element {
    let flat = |head: Element| {
        head.padding_edges(insets(12.0, 16.0, 13.0, 16.0))
            .background(SURFACE)
            .border_edges(insets(0.0, 0.0, 1.0, 0.0), LINE_COLOR)
    };
    match kind {
        ItemKind::Row => flat(item_head(item_row, [32.0, 16.0], None)),
        ItemKind::Media => flat(item_head(
            item_row,
            [56.0, 8.0],
            Some(item_badges(item_row)),
        )),
        ItemKind::Card => {
            let body = styled_text(item_row.field(|item| item.body.clone()), 14.0, TEXT_COLOR);
            let card = column()
                .padding(13.0)
                .radius(12.0)
                .border(1.0, LINE_COLOR)
                .background(SURFACE)
                .child(item_head(item_row, [32.0, 16.0], None))
                .child(body.padding_edges(insets(8.0, 0.0, 0.0, 0.0)))
                .child(item_badges(item_row));
            column().padding_edges(symmetric(8.0, 12.0)).child(card)
        }
    }
}

fn items(scenario: &Rc<MountedScenario>, count: usize) -> Element {
    let scenario = Rc::clone(scenario);
    let list = measured_list(count, ITEM_HEIGHT, move |index| {
        let scenario = Rc::clone(&scenario);
        let item_row = ItemRow { scenario, index };
        let kind = item_row.field(|item| item.kind);
        let kind = move || vec![kind()];
        column().each(kind, |kind| *kind, move |kind| item(&item_row, kind))
    });
    list.grow(1.0)
}

fn scrollable_scenario(scenario: &Rc<MountedScenario>, is_changed: Signal<bool>) -> Element {
    let root = match (&*scenario.data, scenario.name.as_str()) {
        (Data::Chain { depth }, _) => nested_chain(*depth),
        (Data::Tree(root), "relayout-style") => tree_node(root, false, Some(is_changed)),
        (Data::Tree(root), "relayout-resize") => {
            let part = move || if is_changed.get() { 0.8 } else { 1.0 };
            let frame = column().width_fraction(part);
            frame.child(tree_node(root, false, None))
        }
        (Data::Tree(root), _) => tree_node(root, false, None),
        (Data::Tiles { .. }, "insert-remove") => growing_tiles(scenario, is_changed),
        (Data::Tiles { tiles: some, .. }, _) => tiles().children(some.iter().map(tile)),
        (Data::Dashboard { nav, stats, rows }, _) => dashboard(nav, stats, rows),
        (Data::Texts(texts), _) => column()
            .padding_edges(insets(12.0, 12.0, 20.0, 12.0))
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
    let status = styled_text(move || board.status.get(), 11.0, MUTED_COLOR);
    let bar = row().height(24.0).padding_edges(symmetric(4.0, 8.0));
    column()
        .fill()
        .background(BACKGROUND)
        .padding_edges(safe_area)
        .child(bar.background(SURFACE).child(status))
        .each(
            move || board.scenario.get().into_iter().collect(),
            |scenario| scenario.id,
            move |scenario| match &*scenario.data {
                Data::List(all) => items(&scenario, all.len()),
                _ => scrollable_scenario(&scenario, board.is_changed),
            },
        )
}
