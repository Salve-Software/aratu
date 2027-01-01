//! What the screen that changes at random is made of.

use std::rc::Rc;

use super::pad::{Ink, pad};
use crate::{
    Anchor, Corners, Element, Gradient, Insets, NativeView, Rgba, Section, SectionRow, Selection,
    Shadow, Signal, Spring, Transition, column, list, measured_list, native, overlay, rich, row,
    scroll, section_list, show, signal, span, text, text_area, variable_list,
};

pub(super) const SCROLLERS: usize = 17;

const COLORS: [Rgba; 4] = [
    Rgba::rgb(255, 0, 0),
    Rgba::rgb(0, 160, 0),
    Rgba::rgb(0, 0, 255),
    Rgba::rgb(40, 40, 40),
];
const WORDS: [&str; 6] = ["the", "crab", "goes", "sideways", "again", "á"];

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Item {
    pub(super) id: u32,
    pub(super) words: usize,
    pub(super) color: usize,
    pub(super) height: f32,
    pub(super) hidden: bool,
    pub(super) open: bool,
    pub(super) lifted: f32,
    pub(super) faded: f32,
    pub(super) moved: [f32; 2],
    pub(super) grown: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Page {
    pub(super) size: (f32, f32, f32),
    pub(super) padding: f32,
    pub(super) gap: f32,
    pub(super) header: Option<usize>,
    pub(super) badge: Option<[f32; 2]>,
    pub(super) viewed: Option<u32>,
    pub(super) items: Vec<Item>,
    pub(super) rows: usize,
    pub(super) entries: Vec<u32>,
    pub(super) columns: usize,
    pub(super) sections: Option<(usize, usize)>,
    pub(super) story: usize,
    pub(super) note: String,
    pub(super) picked: Selection,
    pub(super) ink: Ink,
    pub(super) tint: f32,
    pub(super) bars: [f32; 2],
    pub(super) scrolled: [f64; SCROLLERS],
    pub(super) held: Option<(u32, f32)>,
    pub(super) has_soft_ends: bool,
    pub(super) is_mirrored: bool,
}

impl Page {
    pub(super) fn anchor(&self) -> Option<Anchor> {
        let (held, at) = self.held?;
        let row = self.entries.iter().position(|entry| *entry == held)?;
        Some(Anchor { row, at })
    }

    fn insets(&self) -> Insets {
        let [top, bottom] = self.bars;
        Insets {
            top,
            bottom,
            ..Insets::default()
        }
    }

    fn insets_around(&self) -> Insets {
        let Insets { top, bottom, .. } = self.insets();
        Insets {
            top,
            bottom,
            left: bottom,
            right: top,
        }
    }
}

#[derive(Clone, Copy)]
pub(super) struct Live {
    pub(super) near: [Signal<bool>; 4],
    pub(super) scrolled: [Signal<f64>; SCROLLERS],
    pub(super) note: Signal<String>,
    pub(super) picked: Signal<Selection>,
    pub(super) ink: Signal<Ink>,
    pub(super) tint: Signal<f32>,
}

impl Live {
    pub(super) fn of(page: &Page) -> Self {
        Self {
            scrolled: page.scrolled.map(signal),
            note: signal(page.note.clone()),
            picked: signal(page.picked.clone()),
            ink: signal(page.ink.clone()),
            tint: signal(page.tint),
            near: std::array::from_fn(|_| signal(false)),
        }
    }
}

pub(super) fn say(words: usize) -> String {
    let words = (0..words).map(|at| WORDS[at % WORDS.len()]);
    words.collect::<Vec<_>>().join(" ")
}

fn bubble(id: u32) -> Element {
    let place = row().absolute().left((id % 5 * 50) as f32);
    let place = place.top((id / 5 % 18 * 22) as f32);
    place
        .padding(3.0)
        .background(COLORS[1])
        .child(text(format!("over {id}")).font_size(9.0))
}

fn item(first: Item, page: Signal<Page>) -> Element {
    let first_id = first.id;
    let now = Rc::new(move || {
        let found = page
            .get()
            .items
            .into_iter()
            .find(|item| item.id == first.id);
        found.unwrap_or_else(|| first.clone())
    });
    fn of<T: 'static>(
        now: &Rc<impl Fn() -> Item + 'static>,
        get: fn(Item) -> T,
    ) -> impl Fn() -> T + 'static {
        let now = Rc::clone(now);
        move || get(now())
    }
    let aside = Transition::fade().offset([9.0, 0.0]);
    let mark = move || {
        let mark = row().size(14.0, 9.0).background(COLORS[3]).radius(3.0);
        let mark = mark.shared_element(move || first_id, Spring::default());
        mark.transition(aside)
    };
    let hosted = || native(NativeView::default()).size(12.0, 10.0).radius(2.0);
    let line = row()
        .animate_layout(Spring::default())
        .shrink(0.0)
        .height(of(&now, |item| item.height))
        .radius(6.0)
        .corners(Corners::BOTTOM)
        .shadow(of(&now, |item| Shadow {
            color: COLORS[item.color],
            blur: item.lifted * 2.0,
            offset: [0.0, item.lifted],
            spread: 1.0,
        }))
        .inner_shadow(of(&now, |item| Shadow {
            color: COLORS[item.color],
            blur: item.lifted,
            offset: [item.lifted, -1.0],
            spread: 0.5,
        }))
        .gradient(of(&now, |item| {
            let colors = [COLORS[item.color], COLORS[3], COLORS[1]];
            Gradient::new(colors.into_iter().take(2 + item.color % 2)).angle(item.lifted)
        }))
        .border(1.5, COLORS[0])
        .border_edges(Insets::all(1.0), of(&now, |item| COLORS[item.color]))
        .hidden(of(&now, |item| item.hidden))
        .opacity(of(&now, |item| item.faded))
        .offset(of(&now, |item| item.moved))
        .scale(of(&now, |item| item.grown))
        .transition(Transition::fade().scale(0.7).slide([0.5, 0.0]))
        .child(show(of(&now, |item| item.words == 5), hosted))
        .child(overlay(
            of(&now, |item| item.open && item.color == 2),
            move || bubble(first_id),
        ))
        .child(text(of(&now, |item| say(item.words))).font_size(13.0))
        .child(show(of(&now, |item| item.open), mark));
    if !first_id.is_multiple_of(4) {
        return line;
    }
    let spot = row().height(9.0).opacity(of(&now, |item| item.faded));
    let late = || row().size(20.0, 30.0).background(COLORS[1]);
    let spots = column().child(spot.background(of(&now, |item| COLORS[item.color])));
    line.mask(spots.child(show(of(&now, |item| item.open), late)))
}

fn sections((count, rows): (usize, usize), position: Signal<f64>) -> Element {
    let all = (0..count).map(|_| Section {
        header_height: 18.0,
        row_heights: vec![22.0; rows],
    });
    let list = section_list(all, |entry| {
        let said = move || match entry.get() {
            SectionRow::Header { section } => format!("part {section}"),
            SectionRow::Item { section, index } => format!("{section}.{index}"),
        };
        let color = move || match entry.get() {
            SectionRow::Header { .. } => COLORS[3],
            SectionRow::Item { index, .. } => COLORS[index % 3],
        };
        row().background(color).child(text(said).font_size(11.0))
    });
    list.sticky_headers()
        .height(90.0)
        .shrink(0.0)
        .position(position)
}

fn soft_ends(page: Signal<Page>) -> Element {
    let faint = Rgba::new(0, 0, 0, 90);
    let fading = Gradient::new([Rgba::BLACK, faint, Rgba::TRANSPARENT]);
    let end = column().height(move || 6.0 + page.get().gap * 2.0);
    let middle = column().grow(1.0).background(COLORS[3]);
    column().fill().child(middle).child(end.gradient(fading))
}

fn entries(page: Signal<Page>, position: Signal<f64>) -> Element {
    let entry = move |index: usize| page.with(|page| page.entries.get(index).copied().unwrap_or(0));
    let heights = move || {
        let tall = |entry: &u32| 16.0 + (entry % 3) as f32 * 7.5;
        page.with(|page| page.entries.iter().map(tall).collect::<Vec<_>>())
    };
    let row = move |index: Signal<usize>| {
        let shown = move || entry(index.get());
        row()
            .background(move || COLORS[shown() as usize % 4])
            .animate_layout(Spring::default())
            .transition(Transition::fade().scale(0.8))
            .child(text(move || format!("entry {}", shown())).font_size(10.0))
    };
    let list = variable_list(heights, row)
        .keys(entry)
        .kinds(move |index| entry(index) % 3)
        .height(80.0)
        .shrink(0.0)
        .content_insets(move || page.with(Page::insets))
        .anchored(move || page.with(Page::anchor))
        .position(position);
    if page.with(|page| page.has_soft_ends) {
        list.mask(soft_ends(page))
    } else {
        list
    }
}

fn tiles(page: Signal<Page>, position: Signal<f64>) -> Element {
    let entry = move |index: usize| page.with(|page| page.entries.get(index).copied().unwrap_or(0));
    let heights = move || {
        let tall = |entry: &u32| 11.0 + (entry % 4) as f32 * 6.5;
        page.with(|page| page.entries.iter().map(tall).collect::<Vec<_>>())
    };
    let tile = move |index: Signal<usize>| {
        let shown = move || entry(index.get());
        row()
            .background(move || COLORS[shown() as usize % 4])
            .animate_layout(Spring::default())
            .transition(Transition::fade())
            .child(text(shown).font_size(9.0))
    };
    variable_list(heights, tile)
        .keys(entry)
        .headers(move |index| entry(index).is_multiple_of(7))
        .sticky_headers()
        .columns_at_least(37.0)
        .gap(move || page.get().gap)
        .height(70.0)
        .shrink(0.0)
        .content_insets(move || page.with(Page::insets))
        .position(position)
}

// Each row is as tall as was guessed, on all screens, or what was seen of the list before would count.
fn people(page: Signal<Page>, position: Signal<f64>) -> Element {
    let entry = move |index: usize| page.with(|page| page.entries.get(index).copied().unwrap_or(0));
    let person = move |index: Signal<usize>| {
        let shown = move || entry(index.get());
        row()
            .height(16.0)
            .background(move || COLORS[shown() as usize % 4])
            .animate_layout(Spring::default())
            .child(text(move || format!("one {}", shown())).font_size(9.0))
    };
    measured_list(move || page.with(|page| page.entries.len()), 16.0, person)
        .keys(entry)
        .headers(move |index| entry(index) % 5 == 2)
        .sticky_headers()
        .height(66.0)
        .shrink(0.0)
        .position(position)
}

fn cells(page: Signal<Page>, position: Signal<f64>) -> Element {
    let cell = |index: Signal<usize>| {
        row()
            .margin(1.0)
            .background(move || COLORS[index.get() % 4])
            .child(text(move || format!("cell {}", index.get())).font_size(9.0))
    };
    list(move || page.get().rows, 17.0, cell)
        .columns(move || page.get().columns)
        .padding(move || page.get().padding / 2.0)
        .column_gap(3.0)
        .height(60.0)
        .shrink(0.0)
        .position(position)
}

fn shelf(page: Signal<Page>, position: Signal<f64>) -> Element {
    let entry = move |index: usize| page.with(|page| page.entries.get(index).copied().unwrap_or(0));
    let widths = move || {
        let wide = |entry: &u32| 18.0 + (entry % 5) as f32 * 9.5;
        page.with(|page| page.entries.iter().map(wide).collect::<Vec<_>>())
    };
    let card = move |index: Signal<usize>| {
        let shown = move || entry(index.get());
        column()
            .background(move || COLORS[shown() as usize % 4])
            .animate_layout(Spring::default())
            .transition(Transition::fade().slide([0.0, 0.5]))
            .child(text(move || shown().to_string()).font_size(9.0))
    };
    variable_list(widths, card)
        .horizontal()
        .keys(entry)
        .height(22.0)
        .shrink(0.0)
        .gap(move || page.get().gap)
        .position(position)
}

fn talk(page: Signal<Page>, position: Signal<f64>, near: [Signal<bool>; 2]) -> Element {
    let entry = move |index: usize| page.with(|page| page.entries.get(index).copied().unwrap_or(0));
    let heights = move || {
        let tall = |entry: &u32| 12.0 + (entry % 4) as f32 * 5.0;
        page.with(|page| page.entries.iter().map(tall).collect::<Vec<_>>())
    };
    let row = move |index: Signal<usize>| {
        let shown = move || entry(index.get());
        row()
            .background(move || COLORS[shown() as usize % 4])
            .animate_layout(Spring::default())
            .transition(Transition::still().height_fraction(0.0))
            .child(text(move || format!("said {}", shown())).font_size(9.0))
    };
    variable_list(heights, row)
        .keys(entry)
        .stick_to_end()
        .height(move || 40.0 + page.get().padding * 4.0)
        .padding_edges(move || Insets::bottom(page.get().gap))
        .content_insets(move || page.with(Page::insets))
        .shrink(0.0)
        .position(position)
        .near_start(30.0, near[0])
        .near_end(30.0, near[1])
}

fn map(page: Signal<Page>, [down, across]: [Signal<f64>; 2]) -> Element {
    let line = |entry: u32| {
        let far = row().width((entry % 7 * 90) as f32).shrink(0.0);
        let words = text(format!("spot {entry}")).font_size(9.0).shrink(0.0);
        row()
            .background(COLORS[entry as usize % 4])
            .animate_layout(Spring::default())
            .transition(Transition::fade())
            .child(far)
            .child(words)
    };
    scroll()
        .both_ways()
        .scroll_indicator(COLORS[3])
        .scroll_indicator_across(COLORS[2])
        .height(60.0)
        .shrink(0.0)
        .gap(move || page.get().gap)
        .content_insets(move || page.with(Page::insets_around))
        .position(down)
        .position_across(across)
        .each_value(move || page.get().entries, line)
}

fn board(page: Signal<Page>, [across, down]: [Signal<f64>; 2]) -> Element {
    let pile = |entry: u32| {
        let below = row().height((entry % 5 * 25) as f32).shrink(0.0);
        let words = text(format!("pile {entry}")).font_size(9.0).shrink(0.0);
        column()
            .background(COLORS[entry as usize % 4])
            .transition(Transition::fade())
            .child(below)
            .child(words)
    };
    scroll()
        .horizontal()
        .both_ways()
        .scroll_indicator_across(COLORS[3])
        .height(60.0)
        .gap(move || page.get().gap)
        .content_insets(move || page.with(Page::insets_around))
        .position(across)
        .position_across(down)
        .each_value(move || page.get().entries, pile)
}

fn table(page: Signal<Page>, [down, across]: [Signal<f64>; 2]) -> Element {
    let entry = move |index: usize| page.with(|page| page.entries.get(index).copied().unwrap_or(0));
    let line = move |index: Signal<usize>| {
        let cells = (0..5).map(move |cell| {
            let said = text(move || format!("{cell} of {}", entry(index.get())));
            said.font_size(9.0).width(90.0).shrink(0.0)
        });
        row()
            .background(move || COLORS[entry(index.get()) as usize % 4])
            .children(cells)
    };
    list(move || page.with(|page| page.entries.len()), 15.0, line)
        .both_ways()
        .height(60.0)
        .shrink(0.0)
        .position(down)
        .position_across(across)
}

fn columns(page: Signal<Page>, [across, down]: [Signal<f64>; 2]) -> Element {
    let entry = move |index: usize| page.with(|page| page.entries.get(index).copied().unwrap_or(0));
    let one = move |index: Signal<usize>| {
        let cells = (0..5).map(move |cell| {
            let said = text(move || format!("{cell} in {}", entry(index.get())));
            said.font_size(9.0).height(25.0).shrink(0.0)
        });
        column()
            .background(move || COLORS[entry(index.get()) as usize % 4])
            .children(cells)
    };
    list(move || page.with(|page| page.entries.len()), 45.0, one)
        .horizontal()
        .both_ways()
        .height(60.0)
        .position(across)
        .position_across(down)
}

fn viewer(page: Signal<Page>) -> Element {
    let viewed = move || page.with(|page| page.viewed.unwrap_or(0));
    let content = move || {
        let mark = row().fill().background(COLORS[0]).radius(8.0);
        row()
            .size(60.0, 40.0)
            .padding(5.0)
            .background(COLORS[2])
            .transition(Transition::fade().scale(0.8).slide([0.5, 0.0]))
            .child(mark.shared_element(viewed, Spring::default()))
    };
    show(move || page.with(|page| page.viewed.is_some()), content)
        .absolute()
        .right(4.0)
        .bottom(4.0)
}

fn side_by_side<const N: usize>(lists: [Element; N]) -> Element {
    row().shrink(0.0).children(lists.map(|list| list.flex(1.0)))
}

fn story(page: Signal<Page>) -> Element {
    text(move || say(page.get().story))
        .margin(move || page.get().padding / 2.0 - page.get().gap)
        .background(COLORS[2])
        .font_size(15.0)
}

pub(super) fn screen(page: Signal<Page>, live: Live) -> Element {
    let Live {
        scrolled,
        note,
        picked,
        ink,
        tint,
        near,
    } = live;
    let rows = move |index: Signal<usize>| {
        row()
            .margin_edges(move || Insets::vertical(page.get().gap / 2.0))
            .background(move || COLORS[index.get() % 4])
            .child(text(move || format!("row {}", index.get())).font_size(12.0))
    };
    let badge = move || page.get().badge.unwrap_or_default();
    column()
        .fill()
        .background(move || COLORS[1].with_opacity(tint.get()))
        .padding(move || page.get().padding)
        .gap(move || page.get().gap)
        .child(show(
            move || page.get().header.is_some(),
            move || {
                let words = move || say(page.get().header.unwrap_or(0));
                let header = rich(move || vec![span("Part ").bold(), span(words())]);
                let header = header.font_size(20.0).selectable();
                header.transition(Transition::fade())
            },
        ))
        .child(
            text_area(note)
                .selection(picked)
                .placeholder("a note")
                .max_lines(12)
                .font_size(13.0)
                .padding(4.0)
                .background(COLORS[3]),
        )
        .child(
            scroll()
                .grow(1.0)
                .scroll_indicator(COLORS[3])
                .content_insets(move || page.with(Page::insets))
                .position(scrolled[0])
                .near_start(0.0, near[2])
                .near_end(200.0, near[3])
                .child(story(page))
                .child(pad(page, ink))
                .each_once(
                    move || page.get().items,
                    |item| item.id,
                    move |spec| item(spec, page),
                ),
        )
        .child(
            list(move || page.get().rows, 24.0, rows)
                .kinds(|index| index % 5 == 0)
                .height(100.0)
                .shrink(0.0)
                .position(scrolled[1]),
        )
        .child(side_by_side([
            entries(page, scrolled[3]),
            talk(page, scrolled[4], [near[0], near[1]]),
        ]))
        .child(shelf(page, scrolled[5]))
        .child(side_by_side([
            tiles(page, scrolled[14]),
            cells(page, scrolled[15]),
            people(page, scrolled[16]),
        ]))
        .child(side_by_side([
            map(page, [scrolled[6], scrolled[7]]),
            board(page, [scrolled[10], scrolled[11]]),
        ]))
        .child(side_by_side([
            table(page, [scrolled[8], scrolled[9]]),
            columns(page, [scrolled[12], scrolled[13]]),
        ]))
        .child(column().shrink(0.0).each_value(
            move || page.get().sections.into_iter().collect::<Vec<_>>(),
            move |shape| sections(shape, scrolled[2]),
        ))
        .child(show(
            move || page.get().badge.is_some(),
            move || {
                row()
                    .absolute()
                    .left(move || badge()[0])
                    .top(move || badge()[1])
                    .size(30.0, 12.0)
                    .background(COLORS[1])
                    .animate_layout(Spring::default())
            },
        ))
        .child(viewer(page))
}
