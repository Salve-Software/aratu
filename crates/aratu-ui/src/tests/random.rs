//! Random changes to a mounted screen, which must look like the same screen mounted anew.

use std::rc::Rc;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use aratu_scene::{QuadKind, Rect, Scene};
use aratu_shell::{Key, Modifiers};

use crate::host::{baking, mounting, placing, testing, writing};
use crate::{
    Corners, Element, Gradient, Insets, NativeView, Rgba, Section, SectionRow, Shadow, Signal,
    Spring, Transition, animation, batch, column, fling, list, mount, native, row, scroll,
    section_list, show, signal, text, text_area, variable_list,
};

const COLORS: [Rgba; 4] = [
    Rgba::rgb(255, 0, 0),
    Rgba::rgb(0, 160, 0),
    Rgba::rgb(0, 0, 255),
    Rgba::rgb(40, 40, 40),
];
const WORDS: [&str; 6] = ["the", "crab", "goes", "sideways", "again", "á"];

/// An item as plain data, which any thread can mount.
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

/// All that a screen depends on.
#[derive(Clone, Debug, PartialEq)]
struct Page {
    size: (f32, f32, f32),
    padding: f32,
    gap: f32,
    header: Option<usize>,
    badge: Option<[f32; 2]>,
    items: Vec<Item>,
    rows: usize,
    entries: Vec<u32>,
    sections: Option<(usize, usize)>,
    story: usize,
    note: String,
    scrolled: [f64; 4],
}

/// The parts of a page that change on their own too: how far its lists went, and what is written.
#[derive(Clone, Copy)]
struct Live {
    scrolled: [Signal<f64>; 4],
    note: Signal<String>,
}

impl Live {
    fn of(page: &Page) -> Self {
        Self {
            scrolled: page.scrolled.map(signal),
            note: signal(page.note.clone()),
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

fn item(first: Item, page: Signal<Page>) -> Element {
    let now = Rc::new(move || {
        let found = page
            .get()
            .items
            .into_iter()
            .find(|item| item.id == first.id);
        found.unwrap_or_else(|| first.clone())
    });
    /// A property of the item as it is now.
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
        .child(text(of(&now, |item| say(item.words))).font_size(13.0))
        .child(show(of(&now, |item| item.open), mark))
}

/// Sections of a header and `rows` rows each, whose headers stay at the top.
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

/// A list of the page's entries, whose rows are told apart by them, as tall as each is.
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
        .height(80.0)
        .shrink(0.0)
        .position(position)
}

fn screen(page: Signal<Page>, Live { scrolled, note }: Live) -> Element {
    let rows = move |index: Signal<usize>| {
        row()
            .background(move || COLORS[index.get() % 4])
            .child(text(move || format!("row {}", index.get())).font_size(12.0))
    };
    let badge = move || page.get().badge.unwrap_or_default();
    column()
        .fill()
        .padding(move || page.get().padding)
        .gap(move || page.get().gap)
        .child(show(
            move || page.get().header.is_some(),
            move || {
                let header = text(move || say(page.get().header.unwrap_or(0))).font_size(20.0);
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
                .position(scrolled[0])
                .child(text(move || say(page.get().story)).font_size(15.0))
                .each(
                    move || page.get().items,
                    |item| item.id,
                    move |spec| item(spec, page),
                ),
        )
        .child(
            list(move || page.get().rows, 24.0, rows)
                .height(100.0)
                .shrink(0.0)
                .position(scrolled[1]),
        )
        .child(entries(page, scrolled[3]))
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
}

/// What a scene shows: every box, glyph and thumb in sight, wherever its slot and layer are.
fn shown(scene: &Scene) -> Vec<[i64; 11]> {
    let mut marks = Vec::new();
    for id in scene.order() {
        let layer = &scene[*id];
        let place = layer.placement();
        let mut mark = |rect: Rect, kind: i64, style: [f32; 4]| {
            if rect.w <= 0.0 || rect.h <= 0.0 || place.opacity <= 0.0 {
                return;
            }
            let [x, y] = place.offset;
            let there = place.transform.bounds(rect.at(rect.x + x, rect.y + y));
            let clip = place.clip.unwrap_or(Rect::new(-1e6, -1e6, 2e6, 2e6));
            let across = there.x < clip.x + clip.w && clip.x < there.x + there.w;
            let down = there.y < clip.y + clip.h && clip.y < there.y + there.h;
            if !(across && down && clip.w > 0.0 && clip.h > 0.0) {
                return;
            }
            let round = |value: f32| (f64::from(value) * 32.0).round() as i64;
            let [a, b, c, d] = style.map(round);
            let [x, y, w, h] = [there.x, there.y, there.w, there.h].map(round);
            let cut = [clip.x, clip.y, clip.w, clip.h].map(round);
            let cut = cut.iter().fold(0_i64, |sum, side| {
                sum.wrapping_mul(1_000_003).wrapping_add(*side)
            });
            marks.push([kind, x, y, w, h, a, b, c, d, round(place.opacity), cut]);
        };
        for (rect, style) in layer.quads.rects().iter().zip(layer.quads.styles()) {
            let color = u32::from_le_bytes(style.fill.0) as f32;
            let other = u32::from_le_bytes(style.border_color.0) as f32;
            let round = style.corner_radius() + f32::from(style.rounded().bits()) / 32.0;
            let extent = match style.kind() {
                QuadKind::Box => style.border_width(),
                QuadKind::Gradient { radians } => 1_000.0 + radians,
                QuadKind::Shadow { blur } => 2_000.0 + blur,
            };
            mark(*rect, 0, [color, other, round, extent]);
        }
        for (rect, style) in layer.glyphs.rects().iter().zip(layer.glyphs.styles()) {
            let color = u32::from_le_bytes(style.color.0) as f32;
            let ink = ink(&scene.atlas, style.atlas) as f32;
            mark(*rect, 1, [color, ink, 0.0, 0.0]);
        }
        if let Some(guest) = layer.guest() {
            mark(guest.rect, 2, [guest.style.corner_radius(), 0.0, 0.0, 0.0]);
        }
    }
    marks.sort_unstable();
    marks
}

/// Tells one glyph from another, wherever in the atlas it is.
fn ink(atlas: &aratu_scene::Atlas, [x, y, width, height]: [u16; 4]) -> u16 {
    let across = atlas.size().0 as usize;
    let row = |row: u16| &atlas.pixels()[usize::from(row) * across + usize::from(x)..];
    let texels = (y..y + height).flat_map(|at| &row(at)[..usize::from(width)]);
    texels.fold(0, |sum: u16, texel| {
        sum.rotate_left(3).wrapping_add(u16::from(*texel))
    })
}

/// Mounts pages from nothing, on a thread that has no other screen, and tells what each shows.
fn anew(pages: &Receiver<Page>, shows: &Sender<(Vec<[i64; 11]>, [f64; 4])>) {
    testing::set_culling(false);
    for page in pages {
        mounting::reset();
        let live = Live::of(&page);
        let (width, height, scale) = page.size;
        let page = signal(page);
        let mut scene = Scene::new();
        mount(&mut scene, screen(page, live), width, height, scale);
        testing::show_thumbs();
        flush(&mut scene);
        testing::sharpen_now(&mut scene);
        let at = live.scrolled.map(|position| position.get());
        if shows.send((shown(&scene), at)).is_err() {
            break;
        }
    }
}

/// Makes one change, and returns a name for it.
fn change(page: &mut Page, random: &mut Random, ids: &mut u32) -> &'static str {
    let at =
        |random: &mut Random, page: &Page| random.below(page.items.len().max(1) as u32) as usize;
    let some = !page.items.is_empty();
    match random.below(30) {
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
            page.size.2 = random.pick(&[1.0, 2.0, 3.0]);
            "scale"
        }
        12 | 13 => {
            let far = random.pick(&[300, 300, 9_000]);
            page.scrolled[0] += f64::from(random.below(far)) - f64::from(far) * 0.4;
            "scroll"
        }
        14 | 15 => {
            let list = random.pick(&[1, 2, 3]);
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

/// Throws one of the lists, tells the scene, and lets some time go by in glides that go on.
fn glide(scene: &mut Scene, scrolled: [Signal<f64>; 4], random: &mut Random) -> &'static str {
    if random.below(2) == 0 {
        let speed = random.pick(&[-6_000.0, -500.0, 800.0, 3_000.0, 9_000.0]);
        fling(random.pick(&scrolled), speed);
        testing::coast(0.0);
    }
    if !(0..3).any(|_| baking::bake(scene)) {
        return "still";
    }
    for _ in 0..random.below(4) {
        testing::pass(Duration::from_millis(u64::from(random.below(400))));
        baking::catch_up(Instant::now());
        flush(scene);
    }
    "glide"
}

/// Makes some changes, lets the scene have them, and maybe has it told the way they go.
fn animate(scene: &mut Scene, random: &mut Random) -> &'static str {
    flush(scene);
    let moves = animation::running();
    if random.below(2) == 0 {
        baking::bake(scene);
    }
    baking::thaw();
    animation::pass(random.pick(&[0.0, 0.02, 0.1, 0.3, 2.0]));
    flush(scene);
    match moves {
        true => "on the way",
        false => "nothing moves",
    }
}

/// Lets all that moves come to rest, and what leaves be gone.
fn rest(scene: &mut Scene) {
    baking::thaw();
    flush(scene);
    for _ in 0..200 {
        if !animation::running() {
            return;
        }
        animation::pass(0.25);
        flush(scene);
    }
    panic!("it never rests");
}

/// Writes in the note as a person would, with keys, and leaves it.
fn write(scene: &mut Scene, note: Signal<String>, random: &mut Random) -> &'static str {
    let node = (0..400).find_map(|y| {
        testing::press(scene, 40.0, y as f32);
        writing::text_input()
    });
    if node.is_none() {
        return "nowhere to write";
    }
    for _ in 0..random.below(6) {
        let key = random.pick(&[Key::Up, Key::Down, Key::Home, Key::End, Key::Backspace]);
        let shift = random.below(3) == 0;
        writing::key(
            key,
            Modifiers {
                shift,
                ..Modifiers::default()
            },
        );
        writing::type_text(random.pick(&["a", "crab ", "\n", ""]));
        if random.below(2) == 0 {
            flush(scene);
        }
    }
    assert!(note.get().len() < 10_000);
    writing::leave_field();
    "write"
}

fn flush(scene: &mut Scene) {
    let (width, height, scale) = testing::view();
    placing::flush(scene, width, height, scale);
}

/// Compares a screen after each of some rounds with one mounted anew; counts what it did.
fn compare(
    seed: u32,
    rounds: u32,
    pages: &Sender<Page>,
    shows: &Receiver<(Vec<[i64; 11]>, [f64; 4])>,
) -> [usize; 3] {
    let mut random = Random(seed);
    let mut ids = 5;
    let mut now = Page {
        size: (260.0, 420.0, 2.0),
        padding: 6.0,
        gap: 4.0,
        header: Some(3),
        badge: None,
        items: (1..=ids).map(|id| random.item(id)).collect(),
        rows: 40,
        entries: (1..=30).collect(),
        sections: None,
        story: 0,
        note: String::new(),
        scrolled: [0.0; 4],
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
        story.push(glide(&mut scene, scrolled, &mut random));
        if random.below(4) == 0 {
            story.push(write(&mut scene, live.note, &mut random));
        }
        for more in (0..=random.below(3)).rev() {
            now.note = live.note.get();
            let before = scrolled.map(|position| position.get());
            now.scrolled = before;
            for _ in 0..random.below(4) {
                story.push(change(&mut now, &mut random, &mut ids));
            }
            batch(|| {
                page.set(now.clone());
                live.note.set(now.note.clone());
                for at in [0, 1, 3] {
                    if now.scrolled[at] != before[at] {
                        scrolled[at].set(now.scrolled[at]);
                    }
                }
            });
            let (width, height, scale) = now.size;
            placing::flush(&mut scene, width, height, scale);
            if more > 0 {
                story.push(animate(&mut scene, &mut random));
            }
        }
        rest(&mut scene);
        testing::show_thumbs();
        testing::rewind_fields();
        flush(&mut scene);
        testing::sharpen_now(&mut scene);
        now.scrolled = scrolled.map(|position| position.get());

        pages.send(now.clone()).expect("the other thread is there");
        let (anew, at) = shows.recv().expect("it mounted the page");
        let here = shown(&scene);
        let last = &story[story.len().saturating_sub(6)..];
        assert_eq!(
            at, now.scrolled,
            "seed {seed}, round {round}, after {last:?}"
        );
        if here != anew {
            let extra: Vec<_> = here
                .iter()
                .filter(|mark| !anew.contains(mark))
                .take(4)
                .collect();
            let missing: Vec<_> = anew
                .iter()
                .filter(|mark| !here.contains(mark))
                .take(4)
                .collect();
            panic!(
                "seed {seed}, round {round}, after {last:?}: {} marks and {} anew\n\
                 only here: {extra:?}\nonly anew: {missing:?}\n{now:#?}",
                here.len(),
                anew.len()
            );
        }
    }
    ["glide", "write", "on the way"]
        .map(|wanted| story.iter().filter(|act| **act == wanted).count())
}

fn run(seeds: std::ops::Range<u32>, rounds: u32) {
    let ((pages, to_mount), (mounted, shows)) = (channel(), channel());
    let other = std::thread::spawn(move || anew(&to_mount, &mounted));
    let count = seeds.len();
    let seen = seeds.map(|seed| compare(seed, rounds, &pages, &shows));
    let seen = seen.fold([0; 3], |sum, one| {
        std::array::from_fn(|at| sum[at] + one[at])
    });
    let [glides, writes, moves] = seen;
    assert!(glides > count * 5, "{glides} glides");
    assert!(writes > count * 2, "written {writes} times");
    assert!(moves > count * 5, "changed {moves} times on the way");
    drop(pages);
    other.join().expect("nothing failed there");
}

#[test]
fn a_screen_changed_at_random_looks_as_if_mounted_anew() {
    run(0..30, 30);
}
