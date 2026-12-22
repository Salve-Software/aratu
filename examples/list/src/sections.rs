//! A list with sticky section headers, and a tab bar that scrolls to a section.

use aratu_ui::{
    Element, Insets, Memo, Rgba, Section, SectionRow, Signal, Spring, column, effect,
    horizontal_scroll, memo, row, safe_area, section_list, signal, spring, text,
};

use crate::{ACCENTS, BACKGROUND, MUTED_COLOR, ROW_COLOR, SELECTED_COLOR, TEXT_COLOR};

const ROWS_PER_SECTION: usize = 20;
const HEADER_HEIGHT: f32 = 40.0;
const ROW_HEIGHT: f32 = 56.0;
const GAP: f32 = 6.0;
const SECTION_HEIGHT: f64 =
    (HEADER_HEIGHT + GAP + ROWS_PER_SECTION as f32 * (ROW_HEIGHT + GAP)) as f64;
const TAB_WIDTH: f32 = 104.0;
const MAX_TABS: usize = 8;
const INDICATOR_COLOR: Rgba = Rgba::new(148, 163, 184, 170);

fn tab_sections(sections: usize) -> Vec<usize> {
    if sections <= MAX_TABS {
        return (0..sections).collect();
    }
    let last = MAX_TABS - 1;
    (0..MAX_TABS)
        .map(|tab| tab * (sections - 1) / last)
        .collect()
}

fn tab_bar(sections: usize, position: Signal<f64>) -> Element {
    let targets = tab_sections(sections);
    let tabs = targets.clone();
    let active = memo(move || {
        let section = (position.get() / SECTION_HEIGHT) as usize;
        targets
            .partition_point(|target| *target <= section)
            .saturating_sub(1)
    });
    let underline_x = signal(0.0);
    effect(move || {
        let target = active.get() as f32 * TAB_WIDTH;
        spring(underline_x, target, Spring::default());
    });
    let tabs = tabs.into_iter().enumerate().map(|(tab, section)| {
        let is_active = move || active.get() == tab;
        let label = text(format!("Group {}", section + 1))
            .font_size(14.0)
            .color(move || if is_active() { TEXT_COLOR } else { MUTED_COLOR });
        row()
            .size(TAB_WIDTH, 38.0)
            .center()
            .background(ROW_COLOR)
            .on_tap(move || position.set(section as f64 * SECTION_HEIGHT))
            .child(label)
    });
    let underline = row()
        .size(TAB_WIDTH, 3.0)
        .background(ACCENTS[0])
        .offset(move || [underline_x.get(), 0.0]);
    horizontal_scroll()
        .height(50.0)
        .shrink(0.0)
        .scroll_indicator(INDICATOR_COLOR)
        .child(column().child(row().children(tabs)).child(underline))
}

fn list_row(at: Memo<SectionRow>, selected: Signal<Option<SectionRow>>) -> Element {
    let is_header = move || matches!(at.get(), SectionRow::Header { .. });
    let is_selected = move || selected.get() == Some(at.get());
    let accent = move || match at.get() {
        SectionRow::Header { section } | SectionRow::Item { section, .. } => {
            ACCENTS[section % ACCENTS.len()]
        }
    };
    let title = text(move || match at.get() {
        SectionRow::Header { section } => format!("Group {}", section + 1),
        SectionRow::Item { section, index } => {
            format!("Row {}", section * ROWS_PER_SECTION + index + 1)
        }
    });
    let hint = text(move || {
        let hint = if is_selected() {
            "Selected"
        } else {
            "Tap to select"
        };
        hint.to_owned()
    });
    let labels = column()
        .child(title.font_size(16.0).color(TEXT_COLOR))
        .child(hint.font_size(12.0).color(MUTED_COLOR).hidden(is_header));
    row()
        .padding(10.0)
        .gap(12.0)
        .radius(9.0)
        .background(move || {
            if is_header() {
                BACKGROUND
            } else if is_selected() {
                SELECTED_COLOR
            } else {
                ROW_COLOR
            }
        })
        .on_tap(move || {
            if !is_header() {
                selected.set((!is_selected()).then_some(at.get()));
            }
        })
        .child(row().width(4.0).radius(2.0).background(accent))
        .child(labels)
}

pub(crate) fn screen(count: usize, position: Signal<f64>) -> Element {
    let section_count = count.div_ceil(ROWS_PER_SECTION);
    let sections = (0..section_count).map(|section| {
        let rows = (count - section * ROWS_PER_SECTION).min(ROWS_PER_SECTION);
        Section {
            header_height: HEADER_HEIGHT,
            row_heights: vec![ROW_HEIGHT; rows],
        }
    });
    let selected = signal(None);
    let list = section_list(sections, move |at| list_row(at, selected))
        .sticky_headers()
        .gap(GAP)
        .position(position)
        .scroll_indicator(INDICATOR_COLOR);
    let summary = format!("{count} rows in {section_count} groups");
    let header = column()
        .gap(10.0)
        .child(text("Aratu").font_size(22.0).color(TEXT_COLOR))
        .child(text(summary).font_size(14.0).color(MUTED_COLOR));
    column()
        .fill()
        .background(BACKGROUND)
        .padding_edges(|| safe_area() + Insets::all(16.0))
        .gap(10.0)
        .child(header)
        .children((section_count > 0).then(|| tab_bar(section_count, position)))
        .child(list)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_list_has_a_few_tabs_from_the_first_section_to_the_last() {
        assert!(tab_sections(0).is_empty());
        assert_eq!(tab_sections(3), [0, 1, 2]);
        let tabs = tab_sections(5_000);
        assert_eq!(tabs.len(), MAX_TABS);
        assert_eq!((tabs.first(), tabs.last()), (Some(&0), Some(&4_999)));
        assert!(tabs.is_sorted());
    }
}
