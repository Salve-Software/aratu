//! A sectioned feed with horizontal shortcuts and a spring-driven selection mark.

use aratu_ui::{
    Element, Memo, Rgba, Section, SectionRow, Signal, Spring, column, effect, horizontal_scroll,
    memo, row, safe_area, section_list, signal, spring, text,
};

use crate::{ACCENTS, BACKGROUND, INK, MUTED, PANEL, PICKED};

const GROUP: usize = 20;
const HEADER: f32 = 40.0;
const ITEM: f32 = 56.0;
const GAP: f32 = 6.0;
const TAB: f32 = 104.0;
const STRIDE: f64 = (HEADER + GAP + GROUP as f32 * (ITEM + GAP)) as f64;
const THUMB: Rgba = Rgba::new(148, 163, 184, 170);

/// At most eight evenly spaced destinations, including the last section.
fn shortcuts(groups: usize) -> Vec<usize> {
    match groups {
        0..=8 => (0..groups).collect(),
        _ => (0..8).map(|slot| slot * (groups - 1) / 7).collect(),
    }
}

fn navigation(groups: usize, position: Signal<f64>) -> Element {
    let targets = shortcuts(groups);
    let lookup = targets.clone();
    let active = memo(move || {
        let section = (position.get() / STRIDE) as usize;
        lookup
            .partition_point(|target| *target <= section)
            .saturating_sub(1)
    });
    let mark = signal(0.0);
    effect(move || spring(mark, active.get() as f32 * TAB, Spring::default()));
    let tabs = targets.into_iter().enumerate().map(|(slot, section)| {
        row()
            .size(TAB, 38.0)
            .center()
            .background(PANEL)
            .on_tap(move || position.set(section as f64 * STRIDE))
            .child(
                text(format!("Group {}", section + 1))
                    .font_size(14.0)
                    .color(move || if active.get() == slot { INK } else { MUTED }),
            )
    });
    horizontal_scroll()
        .height(50.0)
        .shrink(0.0)
        .scroll_indicator(THUMB)
        .child(
            column().child(row().children(tabs)).child(
                row()
                    .size(TAB, 3.0)
                    .background(ACCENTS[0])
                    .offset(move || [mark.get(), 0.0]),
            ),
        )
}

fn entry(at: Memo<SectionRow>, picked: Signal<Option<SectionRow>>) -> Element {
    let accent = move || {
        let section = match at.get() {
            SectionRow::Header { section } | SectionRow::Item { section, .. } => section,
        };
        ACCENTS[section % ACCENTS.len()]
    };
    row()
        .padding(10.0)
        .gap(12.0)
        .radius(9.0)
        .background(move || match at.get() {
            SectionRow::Header { .. } => BACKGROUND,
            item if Some(item) == picked.get() => PICKED,
            _ => PANEL,
        })
        .on_tap(move || {
            let item = at.get();
            if matches!(item, SectionRow::Item { .. }) {
                picked.update(|old| *old = (Some(item) != *old).then_some(item));
            }
        })
        .child(row().width(4.0).radius(2.0).background(accent))
        .child(
            column()
                .child(
                    text(move || match at.get() {
                        SectionRow::Header { section } => format!("Group {}", section + 1),
                        SectionRow::Item { section, index } => {
                            format!("Row {}", section * GROUP + index + 1)
                        }
                    })
                    .font_size(16.0)
                    .color(INK),
                )
                .child(
                    text(move || {
                        if picked.get() == Some(at.get()) {
                            "Selected".to_owned()
                        } else {
                            "Tap to select".to_owned()
                        }
                    })
                    .font_size(12.0)
                    .color(MUTED)
                    .hidden(move || matches!(at.get(), SectionRow::Header { .. })),
                ),
        )
}

pub fn section_screen(count: usize, position: Signal<f64>) -> Element {
    let groups = count.div_ceil(GROUP);
    let sections = (0..groups).map(|section| Section {
        header_height: HEADER,
        row_heights: vec![ITEM; (count - section * GROUP).min(GROUP)],
    });
    let picked = signal(None);
    let mut root = column()
        .fill()
        .background(BACKGROUND)
        .padding_edges(|| safe_area() + aratu_ui::Insets::all(16.0))
        .gap(10.0)
        .child(text("Aratu").font_size(22.0).color(INK))
        .child(
            text(format!("{count} rows in {groups} groups"))
                .font_size(14.0)
                .color(MUTED),
        );
    if groups > 0 {
        root = root.child(navigation(groups, position));
    }
    root.child(
        section_list(sections, move |at| entry(at, picked))
            .sticky_headers()
            .gap(GAP)
            .position(position)
            .scroll_indicator(THUMB),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shortcut_count_is_bounded_for_a_large_feed() {
        assert_eq!(shortcuts(0), []);
        assert_eq!(shortcuts(3), [0, 1, 2]);
        let targets = shortcuts(5000);
        assert_eq!(targets.len(), 8);
        assert_eq!(targets.first(), Some(&0));
        assert_eq!(targets.last(), Some(&4999));
        assert!(targets.windows(2).all(|pair| pair[0] < pair[1]));
    }
}
