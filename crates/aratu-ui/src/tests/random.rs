mod pad;

use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use aratu_scene::Scene;
use aratu_shell::{Key, Modifiers};

use self::pad::{Ink, Painted, pad};
use super::{seeds, shown};
use crate::host::{baking, flush, look_ahead, mounting, testing, text_input};
use crate::{
    Corners, Element, Gradient, Insets, NativeView, Rgba, Section, SectionRow, Shadow, Signal,
    Spring, Transition, animation, batch, column, fling, list, mount, native, overlay, rich, row,
    scroll, section_list, show, signal, span, spring, text, text_area, variable_list,
};

const COLORS: [Rgba; 4] = [
    Rgba::rgb(255, 0, 0),
    Rgba::rgb(0, 160, 0),
    Rgba::rgb(0, 0, 255),
    Rgba::rgb(40, 40, 40),
];
const WORDS: [&str; 6] = ["the", "crab", "goes", "sideways", "again", "á"];

#[derive(Clone, Debug, PartialEq)]
struct Item {
    id: u32,
    words: usize,
    color: usize,
    height: f32,
    hidden: bool,
    open: bool,
    lifted: f32,
    faded: f32,
    moved: [f32; 2],
    grown: f32,
}

#[derive(Clone, Debug, PartialEq)]
struct Page {
    size: (f32, f32, f32),
    padding: f32,
    gap: f32,
    header: Option<usize>,
    badge: Option<[f32; 2]>,
    viewed: Option<u32>,
    items: Vec<Item>,
    rows: usize,
    entries: Vec<u32>,
    sections: Option<(usize, usize)>,
    story: usize,
    note: String,
    ink: Ink,
    tint: f32,
    bars: [f32; 2],
    scrolled: [f64; 5],
}

impl Page {
    fn insets(&self) -> Insets {
        let [top, bottom] = self.bars;
        Insets {
            top,
            bottom,
            ..Insets::default()
        }
    }
}

// The marks on the screen, where each list is, whether their ends are near, and what was drawn.
type Seen = (Vec<[i64; 11]>, [f64; 5], [bool; 4], Painted);

#[derive(Clone, Copy)]
struct Live {
    near: [Signal<bool>; 4],
    scrolled: [Signal<f64>; 5],
    note: Signal<String>,
    ink: Signal<Ink>,
    tint: Signal<f32>,
}

impl Live {
    fn of(page: &Page) -> Self {
        Self {
            scrolled: page.scrolled.map(signal),
            note: signal(page.note.clone()),
            ink: signal(page.ink.clone()),
            tint: signal(page.tint),
            near: std::array::from_fn(|_| signal(false)),
        }
    }
}

struct Random(u32);

impl Random {
    fn below(&mut self, limit: u32) -> u32 {
        self.0 = self.0.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (self.0 >> 16) % limit
    }

    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.below(from.len() as u32) as usize]
    }

    fn item(&mut self, id: u32) -> Item {
        Item {
            id,
            words: self.below(6) as usize,
            color: self.below(4) as usize,
            height: self.pick(&[20.0, 33.5, 48.0]),
            hidden: self.below(6) == 0,
            open: self.below(3) == 0,
            lifted: self.pick(&[0.0, 2.0, 5.5]),
            faded: self.pick(&[1.0, 1.0, 0.5, 0.0]),
            moved: self.pick(&[[0.0, 0.0], [0.0, 0.0], [12.0, -3.0]]),
            grown: self.pick(&[1.0, 1.0, 1.0, 0.8, 2.5]),
        }
    }
}

fn say(words: usize) -> String {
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
    row()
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
        .gradient(of(&now, |item| Gradient {
            from: COLORS[item.color],
            to: COLORS[3],
            radians: item.lifted,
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
        .child(show(of(&now, |item| item.open), mark))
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
    variable_list(heights, row)
        .keys(entry)
        .kinds(move |index| entry(index) % 3)
        .height(80.0)
        .shrink(0.0)
        .content_insets(move || page.with(Page::insets))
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

fn screen(page: Signal<Page>, live: Live) -> Element {
    let Live {
        scrolled,
        note,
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
                .child(
                    text(move || say(page.get().story))
                        .margin(move || page.get().padding / 2.0)
                        .font_size(15.0),
                )
                .child(pad(page, ink))
                .each(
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
        .child(entries(page, scrolled[3]))
        .child(talk(page, scrolled[4], [near[0], near[1]]))
        .child(column().shrink(0.0).each(
            move || page.get().sections.into_iter().collect::<Vec<_>>(),
            |shape| *shape,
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

fn anew(pages: &Receiver<Page>, shows: &Sender<Seen>) {
    testing::set_culling(false);
    for page in pages {
        mounting::reset();
        let live = Live::of(&page);
        let (width, height, scale) = page.size;
        let scrolled = page.scrolled;
        let page = signal(page);
        let mut scene = Scene::new();
        mount(&mut scene, screen(page, live), width, height, scale);
        flush(&mut scene);
        for (at, to) in live.scrolled.iter().zip(scrolled) {
            at.set(to);
        }
        testing::show_thumbs();
        flush(&mut scene);
        testing::sharpen_now(&mut scene);
        let at = live.scrolled.map(Signal::get);
        let near = live.near.map(Signal::get);
        let painted = pad::painted(&scene, scale);
        if shows.send((shown(&scene), at, near, painted)).is_err() {
            break;
        }
    }
}

#[expect(clippy::too_many_lines, reason = "one arm for each kind of change")]
fn change(page: &mut Page, random: &mut Random, ids: &mut u32) -> &'static str {
    let at =
        |random: &mut Random, page: &Page| random.below(page.items.len().max(1) as u32) as usize;
    let some = !page.items.is_empty();
    match random.below(33) {
        32 => {
            page.bars = random.pick(&[[0.0, 0.0], [12.0, 0.0], [7.5, 20.0]]);
            "bars"
        }
        31 => {
            page.tint = random.pick(&[0.0, 0.3, 1.0]);
            "tint"
        }
        30 => {
            let count = page.ink.len();
            match random.below(3) {
                0 => page.ink.clear(),
                1 => page.ink.truncate(count.saturating_sub(3)),
                _ => page
                    .ink
                    .iter_mut()
                    .take(count / 2)
                    .for_each(|at| at[1] += 2.0),
            }
            "ink"
        }
        24.. => {
            let entries = &mut page.entries;
            let place = |random: &mut Random, len: usize| random.below(len as u32 + 1) as usize;
            let at = place(random, entries.len());
            match random.below(8) {
                0 | 1 if at < entries.len() => drop(entries.remove(at)),
                2 if at < entries.len() => entries[at..].reverse(),
                3 => entries.truncate(at),
                4 if at < entries.len() => entries.rotate_left(at),
                5 => drop(entries.drain(..at)),
                6 => {
                    let many = random.pick(&[1, 3, 40]);
                    drop(entries.splice(at..at, *ids + 1..=*ids + many));
                    *ids += many;
                }
                _ => {
                    *ids += 1;
                    entries.insert(at.min(place(random, 4)), *ids);
                }
            }
            "entries"
        }
        23 => {
            let newest = page.items.last().map_or(*ids, |item| item.id);
            let older = at(random, page);
            let older = page.items.get(older).map_or(0, |item| item.id);
            page.viewed = random.pick(&[None, Some(newest), Some(older)]);
            "viewed"
        }
        22 => {
            let shapes = [None, Some((3, 2)), Some((40, 5)), Some((200, 3))];
            page.sections = random.pick(&shapes);
            "sections"
        }
        21 => {
            page.story = random.pick(&[0, 3, 40, 900, 4_000]);
            "story"
        }
        20 => {
            let (lines, words) = random.pick(&[(4, 12), (30, 40)]);
            let lines = (0..random.below(lines)).map(|_| say(random.below(words) as usize));
            page.note = lines.collect::<Vec<_>>().join("\n");
            "note"
        }
        0 | 1 => {
            *ids += 1;
            let (new, place) = (random.item(*ids), at(random, page));
            page.items.insert(place.min(page.items.len()), new);
            "insert"
        }
        2 if some => {
            let gone = at(random, page);
            page.items.remove(gone);
            "remove"
        }
        3 if some => {
            let (a, b) = (at(random, page), at(random, page));
            page.items.swap(a, b);
            "swap"
        }
        4 if random.below(4) == 0 => {
            page.items.clear();
            "clear"
        }
        5 if some => {
            page.items.reverse();
            "reverse"
        }
        6 => {
            page.header = (random.below(2) == 0).then(|| 1 + random.below(9) as usize);
            "header"
        }
        7 => {
            page.padding = random.pick(&[0.0, 6.0, 11.0]);
            page.gap = random.pick(&[0.0, 4.0]);
            "spacing"
        }
        8 => {
            page.badge = (random.below(3) > 0).then(|| random.pick(&[[3.0, 5.0], [80.0, 60.0]]));
            "badge"
        }
        9 => {
            page.rows = random.pick(&[0, 1, 5, 40, 1_000]);
            "rows"
        }
        10 => {
            page.size.0 = random.pick(&[200.0, 260.0, 320.0]);
            page.size.1 = random.pick(&[300.0, 420.0]);
            "resize"
        }
        11 => {
            page.size.2 = random.pick(&[1.0, 2.0, 2.625, 3.0]);
            "scale"
        }
        12 | 13 => {
            let far = random.pick(&[300, 300, 9_000]);
            page.scrolled[0] += f64::from(random.below(far)) - f64::from(far) * 0.4;
            "scroll"
        }
        14 | 15 => {
            let list = random.pick(&[1, 2, 3, 4]);
            page.scrolled[list] += f64::from(random.below(4_000)) - 1_200.0;
            "scroll rows"
        }
        _ if some => {
            let index = at(random, page);
            let new = random.item(page.items[index].id);
            let old = &mut page.items[index];
            match random.below(9) {
                0 => old.words = new.words,
                1 => old.color = new.color,
                2 => old.height = new.height,
                3 => old.hidden = !old.hidden,
                4 => old.open = !old.open,
                5 => old.faded = new.faded,
                7 => old.lifted = new.lifted,
                6 => old.moved = new.moved,
                _ => old.grown = new.grown,
            }
            "item"
        }
        _ => "nothing",
    }
}

fn glide(scene: &mut Scene, scrolled: [Signal<f64>; 5], random: &mut Random) -> &'static str {
    if random.below(2) == 0 {
        let speed = random.pick(&[-6_000.0, -500.0, 800.0, 3_000.0, 9_000.0]);
        fling(random.pick(&scrolled), speed);
        testing::coast(0.0);
    }
    if !(0..3).any(|_| baking::bake(scene)) {
        return "still";
    }
    let is_beside_a_color = animation::needs_frames();
    for _ in 0..random.below(4) {
        testing::pass(Duration::from_millis(u64::from(random.below(400))));
        baking::update_signals(Instant::now());
        animation::advance_frame(random.pick(&[0.01, 0.2]));
        flush(scene);
    }
    if is_beside_a_color {
        "glide beside a color"
    } else {
        "glide"
    }
}

fn animate(scene: &mut Scene, random: &mut Random) -> &'static str {
    flush(scene);
    let moves = animation::needs_frames();
    if random.below(2) == 0 {
        baking::bake(scene);
    }
    baking::unbake();
    animation::advance_by(random.pick(&[0.0, 0.02, 0.1, 0.3, 2.0]));
    flush(scene);
    if moves { "on the way" } else { "nothing moves" }
}

fn rest(scene: &mut Scene) {
    baking::unbake();
    flush(scene);
    for _ in 0..200 {
        if !animation::needs_frames() && !look_ahead::is_behind() {
            return;
        }
        animation::advance_by(0.25);
        flush(scene);
    }
    panic!("it never rests");
}

fn write(scene: &mut Scene, note: Signal<String>, random: &mut Random) -> &'static str {
    let node = (0..400).find_map(|y| {
        testing::press(scene, 40.0, y as f32);
        text_input::text_input()
    });
    if node.is_none() {
        return "nowhere to write";
    }
    for _ in 0..random.below(6) {
        let key = random.pick(&[Key::Up, Key::Down, Key::Home, Key::End, Key::Backspace]);
        let shift = random.below(3) == 0;
        text_input::key(
            key,
            Modifiers {
                shift,
                ..Modifiers::default()
            },
        );
        text_input::type_text(random.pick(&["a", "crab ", "\n", ""]));
        if random.below(2) == 0 {
            flush(scene);
        }
    }
    assert!(note.get().len() < 10_000);
    text_input::leave_field();
    "write"
}

fn flush(scene: &mut Scene) {
    let (width, height, scale) = testing::view();
    flush::flush(scene, width, height, scale);
}

fn expect_the_same(here: &Seen, anew: &Seen, when: &str, page: &Page) {
    let (marks, at, near, painted) = here;
    let (marks_anew, at_anew, near_anew, painted_anew) = anew;
    assert_eq!((at_anew, near_anew), (at, near), "{when}");
    if let Some(difference) = pad::first_difference(painted, painted_anew) {
        panic!("{when}: {difference}");
    }
    if marks == marks_anew {
        return;
    }
    let missing_in = |all: &[[i64; 11]], from: &[[i64; 11]]| {
        let others = from.iter().filter(|mark| !all.contains(mark));
        others.take(4).copied().collect::<Vec<_>>()
    };
    let (extra, missing) = (missing_in(marks_anew, marks), missing_in(marks, marks_anew));
    panic!(
        "{when}: {} marks and {} anew\nonly here: {extra:?}\nonly anew: {missing:?}\n{page:#?}",
        marks.len(),
        marks_anew.len()
    );
}

fn compare(seed: u32, rounds: u32, pages: &Sender<Page>, shows: &Receiver<Seen>) -> [usize; 5] {
    let mut random = Random(seed);
    let mut ids = 5;
    let mut now = Page {
        size: (260.0, 420.0, 2.0),
        padding: 6.0,
        gap: 4.0,
        header: Some(3),
        badge: None,
        viewed: None,
        items: (1..=ids).map(|id| random.item(id)).collect(),
        rows: 40,
        entries: (1..=30).collect(),
        sections: None,
        story: 0,
        note: String::new(),
        ink: vec![[4.0, 4.0], [60.0, 20.0]],
        tint: 0.3,
        bars: [0.0; 2],
        scrolled: [0.0; 5],
    };
    mounting::reset();
    let page = signal(now.clone());
    let live = Live::of(&now);
    let scrolled = live.scrolled;
    let mut scene = Scene::new();
    let (width, height, scale) = now.size;
    mount(&mut scene, screen(page, live), width, height, scale);
    let mut story = Vec::new();

    for round in 0..rounds {
        if random.below(2) == 0 {
            now.tint = random.pick(&[0.0, 0.3, 1.0]);
            spring(live.tint, now.tint, Spring::default());
        }
        story.push(glide(&mut scene, scrolled, &mut random));
        if random.below(4) == 0 {
            story.push(write(&mut scene, live.note, &mut random));
        }
        if random.below(2) == 0 {
            story.push(pad::draw_with_finger(&mut scene, &mut random));
        }
        for more in (0..=random.below(3)).rev() {
            now.note = live.note.get();
            now.ink = live.ink.get();
            let before = scrolled.map(Signal::get);
            now.scrolled = before;
            let tint = now.tint;
            for _ in 0..random.below(4) {
                story.push(change(&mut now, &mut random, &mut ids));
            }
            batch(|| {
                page.set(now.clone());
                live.note.set(now.note.clone());
                live.ink.set(now.ink.clone());
                if now.tint != tint {
                    spring(live.tint, now.tint, Spring::default());
                }
                for at in [0, 1, 3, 4] {
                    if now.scrolled[at] != before[at] {
                        scrolled[at].set(now.scrolled[at]);
                    }
                }
            });
            let (width, height, scale) = now.size;
            if seed % 2 == 1 {
                look_ahead::set_distance([0.0, height / 2.0]);
            }
            flush::flush(&mut scene, width, height, scale);
            if more > 0 {
                story.push(animate(&mut scene, &mut random));
            }
        }
        rest(&mut scene);
        testing::show_thumbs();
        testing::rewind_fields();
        flush(&mut scene);
        testing::sharpen_now(&mut scene);
        now.scrolled = scrolled.map(Signal::get);

        pages.send(now.clone()).expect("the other thread is there");
        let anew = shows.recv().expect("it mounted the page");
        let near = live.near.map(Signal::get);
        let painted = pad::painted(&scene, now.size.2);
        let here = (shown(&scene), now.scrolled, near, painted);
        let last = &story[story.len().saturating_sub(6)..];
        let when = format!("seed {seed}, round {round}, after {last:?}");
        expect_the_same(&here, &anew, &when, &now);
        let out = testing::layer_out_of_its_scroll_view(&scene);
        assert_eq!(out, None, "{when}");
    }
    let acts = [
        "glide",
        "glide beside a color",
        "write",
        "on the way",
        "draw",
    ];
    acts.map(|wanted| story.iter().filter(|act| **act == wanted).count())
}

fn run(seeds: std::ops::Range<u32>, rounds: u32) {
    let ((pages, to_mount), (mounted, shows)) = (channel(), channel());
    let other = std::thread::spawn(move || anew(&to_mount, &mounted));
    let count = seeds.len();
    let seen = seeds.map(|seed| compare(seed, rounds, &pages, &shows));
    let seen = seen.fold([0; 5], |sum, one| {
        std::array::from_fn(|at| sum[at] + one[at])
    });
    let [glides, beside, writes, moves, draws] = seen;
    assert!(glides > count * 5, "{glides} glides");
    assert!(beside > count * 2, "{beside} glides beside a color");
    assert!(writes > count * 2, "written {writes} times");
    assert!(draws > count, "drawn {draws} times");
    assert!(moves > count * 5, "changed {moves} times on the way");
    drop(pages);
    other.join().expect("nothing failed there");
}

#[test]
fn a_screen_changed_at_random_looks_as_if_mounted_anew() {
    run(seeds(30), 30);
}
