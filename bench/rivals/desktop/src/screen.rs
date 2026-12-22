//! The window the specification draws: a header over a list, and two thousand texts on demand.

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use aratu_ui::{
    Element, Rgba, Role, Signal, Weight, column, list, on_cleanup, row, scroll, show, signal, text,
};

use crate::rows::Row;

pub(crate) const WIDTH: f32 = 1100.0;
pub(crate) const HEIGHT: f32 = 700.0;
pub(crate) const VIEWPORT: f32 = HEIGHT - HEADER;
pub(crate) const ROW: f32 = 64.0;
const HEADER: f32 = 56.0;
const MOUNTED: usize = 2_000;
const MOUNTED_ROW: f32 = 28.0;
const FACE: f32 = 36.0;

const BAR: Rgba = Rgba::hex(0xf4f5f7);
const BAR_LINE: Rgba = Rgba::hex(0xe2e5ea);
const LINE: Rgba = Rgba::hex(0xe5e7eb);
const INK: Rgba = Rgba::hex(0x111827);
const MUTED: Rgba = Rgba::hex(0x6b7280);

/// The rows there are elements for, each by the signal that says which one it shows.
#[derive(Clone, Default)]
struct Shown(Rc<RefCell<Vec<Signal<usize>>>>);

impl Shown {
    fn note(&self, index: Signal<usize>) {
        self.0.borrow_mut().push(index);
        let shown = self.clone();
        on_cleanup(move || shown.0.borrow_mut().retain(|known| *known != index));
    }
}

/// What the driver changes on the screen, and what it asks of it.
#[derive(Clone)]
pub(crate) struct Board {
    pub counter: Signal<u64>,
    pub mounted: Signal<bool>,
    pub scrolled: Signal<f64>,
    shown: Shown,
}

impl Board {
    pub(crate) fn new() -> Self {
        Self {
            counter: signal(0),
            mounted: signal(false),
            scrolled: signal(0.0),
            shown: Shown::default(),
        }
    }

    pub(crate) fn toggle(&self) {
        self.mounted.update(|mounted| *mounted = !*mounted);
    }

    /// How many of `rows` no element shows.
    pub(crate) fn missing(&self, rows: Range<usize>) -> usize {
        let shown = self.shown.0.borrow();
        let shows = |row: usize| shown.iter().any(|index| index.get_untracked() == row);
        rows.filter(|row| !shows(*row)).count()
    }
}

fn header(board: &Board) -> Element {
    let Board {
        counter, mounted, ..
    } = *board;
    let toggled = board.clone();
    let button = row()
        .size(104.0, 30.0)
        .radius(6.0)
        .background(LINE)
        .center()
        .on_tap(move || toggled.toggle())
        .accessibility_role(Role::Button)
        .child(
            text(move || match mounted.get() {
                true => "Unmount 2,000".to_owned(),
                false => "Mount 2,000".to_owned(),
            })
            .font_size(12.0)
            .weight(Weight::MEDIUM)
            .color(INK),
        );
    column()
        .height(HEADER)
        .background(BAR)
        .child(
            row()
                .grow(1.0)
                .padding_edges(aratu_ui::Insets {
                    top: 1.0,
                    left: 16.0,
                    right: 16.0,
                    bottom: 0.0,
                })
                .center()
                .child(
                    text("100,000 Rows")
                        .font_size(16.0)
                        .bold()
                        .color(INK)
                        .accessibility_role(Role::Header),
                )
                .child(row().width(8.0))
                .child(text("aratu").font_size(12.0).color(MUTED))
                .child(row().grow(1.0))
                .child(
                    text(move || format!("Counter: {}", counter.get()))
                        .font_size(13.0)
                        .weight(Weight::SEMIBOLD)
                        .color(INK),
                )
                .child(row().width(12.0))
                .child(button),
        )
        .child(row().height(1.0).background(BAR_LINE))
}

fn entry(rows: &Rc<Vec<Row>>, index: Signal<usize>) -> Element {
    let shows = |part: fn(&Row) -> &str| {
        let rows = Rc::clone(rows);
        text(move || part(&rows[index.get()]).to_owned())
    };
    let colors = Rc::clone(rows);
    let words = column()
        .grow(1.0)
        .shrink(1.0)
        .gap(2.0)
        .child(
            shows(|row| &row.title)
                .font_size(14.0)
                .bold()
                .max_lines(1)
                .color(INK),
        )
        .child(
            shows(|row| &row.subtitle)
                .font_size(12.0)
                .max_lines(1)
                .color(MUTED),
        );
    column()
        .height(ROW)
        .child(
            row()
                .grow(1.0)
                .padding_edges(aratu_ui::Insets {
                    top: 1.0,
                    left: 16.0,
                    right: 16.0,
                    bottom: 0.0,
                })
                .gap(12.0)
                .center()
                .child(
                    row()
                        .size(FACE, FACE)
                        .radius(FACE / 2.0)
                        .background(move || colors[index.get()].color),
                )
                .child(words)
                .child(shows(|row| &row.time).font_size(12.0).color(MUTED)),
        )
        .child(
            row()
                .height(1.0)
                .padding_edges(aratu_ui::Insets {
                    left: 64.0,
                    ..aratu_ui::Insets::default()
                })
                .child(row().grow(1.0).background(LINE)),
        )
}

/// Two thousand rows of text over the list, every one an element.
fn overlay() -> Element {
    let label = |index| {
        row()
            .height(MOUNTED_ROW)
            .padding_edges(aratu_ui::Insets {
                left: 16.0,
                right: 16.0,
                ..aratu_ui::Insets::default()
            })
            .center()
            .child(
                text(format!("Mounted row {index}"))
                    .font_size(13.0)
                    .color(INK),
            )
    };
    scroll()
        .grow(1.0)
        .shrink(1.0)
        .background(Rgba::WHITE)
        .children((0..MOUNTED).map(label))
}

pub(crate) fn screen(rows: Rc<Vec<Row>>, board: Board) -> Element {
    let (scrolled, mounted) = (board.scrolled, board.mounted);
    let header = header(&board);
    let count = rows.len();
    let entries = list(count, ROW, move |index| {
        board.shown.note(index);
        entry(&rows, index)
    });
    column()
        .fill()
        .background(Rgba::WHITE)
        .child(header)
        .child(entries.grow(1.0).shrink(1.0).position(scrolled))
        .child(
            show(move || mounted.get(), overlay)
                .absolute()
                .top(HEADER)
                .left(0.0)
                .size(WIDTH, VIEWPORT),
        )
}
