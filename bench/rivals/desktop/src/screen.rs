//! The window of the benchmark: a header over a list, and an overlay with 2,000 texts.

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
const OVERLAY_ROWS: usize = 2_000;
const OVERLAY_ROW_HEIGHT: f32 = 28.0;
const AVATAR_SIZE: f32 = 36.0;

const HEADER_COLOR: Rgba = Rgba::hex(0xf4f5f7);
const HEADER_LINE_COLOR: Rgba = Rgba::hex(0xe2e5ea);
const LINE_COLOR: Rgba = Rgba::hex(0xe5e7eb);
const TEXT_COLOR: Rgba = Rgba::hex(0x111827);
const MUTED_COLOR: Rgba = Rgba::hex(0x6b7280);

#[derive(Clone, Default)]
struct MountedRows(Rc<RefCell<Vec<Signal<usize>>>>);

impl MountedRows {
    fn add(&self, index: Signal<usize>) {
        self.0.borrow_mut().push(index);
        let mounted_rows = self.clone();
        on_cleanup(move || mounted_rows.0.borrow_mut().retain(|known| *known != index));
    }
}

#[derive(Clone)]
pub(crate) struct Board {
    pub counter: Signal<u64>,
    pub mounted: Signal<bool>,
    pub position: Signal<f64>,
    mounted_rows: MountedRows,
}

impl Board {
    pub(crate) fn new() -> Self {
        Self {
            counter: signal(0),
            mounted: signal(false),
            position: signal(0.0),
            mounted_rows: MountedRows::default(),
        }
    }

    pub(crate) fn toggle(&self) {
        self.mounted.update(|mounted| *mounted = !*mounted);
    }

    pub(crate) fn unmounted_count(&self, rows: Range<usize>) -> usize {
        let mounted_rows = self.mounted_rows.0.borrow();
        let shows = |row: usize| {
            mounted_rows
                .iter()
                .any(|index| index.get_untracked() == row)
        };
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
        .background(LINE_COLOR)
        .center()
        .on_tap(move || toggled.toggle())
        .accessibility_role(Role::Button)
        .child(
            text(move || {
                if mounted.get() {
                    "Unmount 2,000".to_owned()
                } else {
                    "Mount 2,000".to_owned()
                }
            })
            .font_size(12.0)
            .weight(Weight::MEDIUM)
            .color(TEXT_COLOR),
        );
    column()
        .height(HEADER)
        .background(HEADER_COLOR)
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
                        .color(TEXT_COLOR)
                        .accessibility_role(Role::Header),
                )
                .child(row().width(8.0))
                .child(text("aratu").font_size(12.0).color(MUTED_COLOR))
                .child(row().grow(1.0))
                .child(
                    text(move || format!("Counter: {}", counter.get()))
                        .font_size(13.0)
                        .weight(Weight::SEMIBOLD)
                        .color(TEXT_COLOR),
                )
                .child(row().width(12.0))
                .child(button),
        )
        .child(row().height(1.0).background(HEADER_LINE_COLOR))
}

fn list_row(rows: &Rc<Vec<Row>>, index: Signal<usize>) -> Element {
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
                .color(TEXT_COLOR),
        )
        .child(
            shows(|row| &row.subtitle)
                .font_size(12.0)
                .max_lines(1)
                .color(MUTED_COLOR),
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
                        .size(AVATAR_SIZE, AVATAR_SIZE)
                        .radius(AVATAR_SIZE / 2.0)
                        .background(move || colors[index.get()].color),
                )
                .child(words)
                .child(shows(|row| &row.time).font_size(12.0).color(MUTED_COLOR)),
        )
        .child(
            row()
                .height(1.0)
                .padding_edges(aratu_ui::Insets {
                    left: 64.0,
                    ..aratu_ui::Insets::default()
                })
                .child(row().grow(1.0).background(LINE_COLOR)),
        )
}

fn overlay() -> Element {
    let label = |index| {
        row()
            .height(OVERLAY_ROW_HEIGHT)
            .padding_edges(aratu_ui::Insets {
                left: 16.0,
                right: 16.0,
                ..aratu_ui::Insets::default()
            })
            .center()
            .child(
                text(format!("Mounted row {index}"))
                    .font_size(13.0)
                    .color(TEXT_COLOR),
            )
    };
    scroll()
        .grow(1.0)
        .shrink(1.0)
        .background(Rgba::WHITE)
        .children((0..OVERLAY_ROWS).map(label))
}

pub(crate) fn screen(rows: Rc<Vec<Row>>, board: Board) -> Element {
    let (position, mounted) = (board.position, board.mounted);
    let header = header(&board);
    let count = rows.len();
    let entries = list(count, ROW, move |index| {
        board.mounted_rows.add(index);
        list_row(&rows, index)
    });
    column()
        .fill()
        .background(Rgba::WHITE)
        .child(header)
        .child(entries.grow(1.0).shrink(1.0).position(position))
        .child(
            show(move || mounted.get(), overlay)
                .absolute()
                .top(HEADER)
                .left(0.0)
                .size(WIDTH, VIEWPORT),
        )
}
