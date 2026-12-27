mod mirror_image;
mod pad;
mod screen;

use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::{Duration, Instant};

use aratu_scene::Scene;
use aratu_shell::{Key, Modifiers};

use self::pad::Painted;
use self::screen::{Item, Live, Page, SCROLLERS, say, screen};
use super::marks::{shown, torn_mask};
use super::seeds;
use crate::editing::Editing;
use crate::host::fields::selection::tell_selections;
use crate::host::{baking, environment, flush, look_ahead, mounting, testing, text_input};
use crate::{Selection, Signal, Spring, animation, batch, fling, mount, scroll_to, signal, spring};

// Where each list is, whether their ends are near, and what is selected in the note.
type Told = ([f64; SCROLLERS], [bool; 4], Selection);

// The marks on the screen, what the signals say, and what was drawn.
type Seen = (Vec<[i64; 11]>, Told, Painted);

// The list whose rows may be held in place.
const ENTRIES: usize = 3;

impl Live {
    fn told(&self) -> Told {
        let near = self.near.map(Signal::get);
        (self.scrolled.map(Signal::get), near, self.picked.get())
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

    fn selection(&mut self) -> Selection {
        Selection {
            anchor: self.below(24) as usize,
            caret: self.below(24) as usize,
            composing: None,
        }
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

fn anew(pages: &Receiver<Page>, shows: &Sender<Seen>) {
    testing::set_culling(false);
    for page in pages {
        mounting::reset();
        environment::set_right_to_left(page.is_mirrored);
        let live = Live::of(&page);
        let (width, height, scale) = page.size;
        let (scrolled, is_held) = (page.scrolled, page.anchor().is_some());
        let page = signal(page);
        let mut scene = Scene::new();
        mount(&mut scene, screen(page, live), width, height, scale);
        flush(&mut scene);
        for (list, (at, to)) in live.scrolled.iter().zip(scrolled).enumerate() {
            if list != ENTRIES || !is_held {
                at.set(to);
            }
        }
        flush(&mut scene);
        testing::sharpen_now(&mut scene);
        testing::show_thumbs(&mut scene);
        let painted = pad::painted(&scene, scale);
        if shows.send((shown(&scene), live.told(), painted)).is_err() {
            break;
        }
    }
}

#[expect(clippy::too_many_lines, reason = "one arm for each kind of change")]
fn change(page: &mut Page, random: &mut Random, ids: &mut u32) -> &'static str {
    let at =
        |random: &mut Random, page: &Page| random.below(page.items.len().max(1) as u32) as usize;
    let some = !page.items.is_empty();
    match random.below(37) {
        36 => {
            page.is_mirrored = !page.is_mirrored;
            "turned around"
        }
        34.. => {
            page.picked = random.selection();
            "picked"
        }
        33 => {
            let entry = random.below(page.entries.len().max(1) as u32) as usize;
            let entry = page.entries.get(entry).copied();
            page.held = entry.zip(random.pick(&[None, Some(0.0), Some(0.5), Some(1.0)]));
            "anchor"
        }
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
            if random.below(2) == 0 {
                page.picked = random.selection();
            }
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
            page.size.1 = random.pick(&[420.0, 540.0]);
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
            let list = 1 + random.below(SCROLLERS as u32 - 1) as usize;
            let far = if list < 6 { 4_000 } else { 400 };
            page.scrolled[list] += f64::from(random.below(far)) - f64::from(far) * 0.3;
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

fn glide(
    scene: &mut Scene,
    scrolled: [Signal<f64>; SCROLLERS],
    page: &mut Page,
    random: &mut Random,
) -> &'static str {
    if random.below(2) == 0 {
        let list = random.below(SCROLLERS as u32) as usize;
        if list == ENTRIES {
            page.held = None;
        }
        if random.below(3) == 0 {
            scroll_to(
                scrolled[list],
                random.pick(&[0.0, 250.0, 6_000.0, f64::MAX]),
            );
        } else {
            let speeds = [-6_000.0, -500.0, 800.0, 3_000.0, 9_000.0];
            fling(scrolled[list], random.pick(&speeds));
        }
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
        if !animation::needs_frames() && !testing::is_behind() {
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
    testing::expect_a_skipped_flush_to_change_nothing(scene);
}

fn expect_the_nearest(told: &Selection, page: &Page) {
    let note = Editing::new(page.note.clone());
    let asked = [page.picked.anchor, page.picked.caret];
    let nearest = asked.map(|at| note.nearest_limit(at));
    assert_eq!([told.anchor, told.caret], nearest, "{:?}", page.note);
}

fn expect_the_same(here: &Seen, anew: &Seen, when: &str, page: &Page) {
    let (marks, told, painted) = here;
    let (marks_anew, told_anew, painted_anew) = anew;
    assert_eq!(told_anew, told, "{when}");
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

fn first_page(random: &mut Random, ids: u32, seed: u32) -> Page {
    Page {
        size: (260.0, 540.0, 2.0),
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
        picked: Selection::default(),
        ink: vec![[4.0, 4.0], [60.0, 20.0]],
        tint: 0.3,
        bars: [0.0; 2],
        scrolled: [0.0; SCROLLERS],
        held: None,
        has_soft_ends: seed.is_multiple_of(3),
        is_mirrored: seed % 3 == 1,
    }
}

fn compare(seed: u32, rounds: u32, pages: &Sender<Page>, shows: &Receiver<Seen>) -> [usize; 5] {
    let mut random = Random(seed);
    let mut ids = 5;
    let mut now = first_page(&mut random, ids, seed);
    mounting::reset();
    environment::set_right_to_left(now.is_mirrored);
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
        story.push(glide(&mut scene, scrolled, &mut now, &mut random));
        page.update(|page| page.held = now.held);
        if random.below(4) == 0 {
            story.push(write(&mut scene, live.note, &mut random));
        }
        if random.below(2) == 0 {
            story.push(pad::draw_with_finger(&mut scene, &mut random));
        }
        for more in (0..=random.below(3)).rev() {
            tell_selections();
            now.note = live.note.get();
            now.picked = live.picked.get();
            now.ink = live.ink.get();
            let before = scrolled.map(Signal::get);
            now.scrolled = before;
            let tint = now.tint;
            for _ in 0..random.below(4) {
                story.push(change(&mut now, &mut random, &mut ids));
            }
            if now.scrolled[ENTRIES] != before[ENTRIES] {
                now.held = None;
            }
            batch(|| {
                page.set(now.clone());
                let is_picked_first = random.below(2) == 0;
                if is_picked_first {
                    live.picked.set(now.picked.clone());
                }
                live.note.set(now.note.clone());
                if !is_picked_first {
                    live.picked.set(now.picked.clone());
                }
                live.ink.set(now.ink.clone());
                if now.tint != tint {
                    spring(live.tint, now.tint, Spring::default());
                }
                for at in (0..SCROLLERS).filter(|at| *at != 2) {
                    if now.scrolled[at] != before[at] {
                        scrolled[at].set(now.scrolled[at]);
                    }
                }
            });
            environment::set_right_to_left(now.is_mirrored);
            let (width, height, scale) = now.size;
            if seed % 2 == 1 {
                look_ahead::set_distance([0.0, height / 2.0]);
            }
            flush::flush(&mut scene, width, height, scale);
            expect_the_nearest(&live.picked.get(), &now);
            if more > 0 {
                story.push(animate(&mut scene, &mut random));
            }
        }
        rest(&mut scene);
        testing::rewind_fields();
        flush(&mut scene);
        testing::sharpen_now(&mut scene);
        testing::show_thumbs(&mut scene);
        now.scrolled = scrolled.map(Signal::get);
        now.picked = live.picked.get();

        pages.send(now.clone()).expect("the other thread is there");
        let anew = shows.recv().expect("it mounted the page");
        let painted = pad::painted(&scene, now.size.2);
        let here = (shown(&scene), live.told(), painted);
        let last = &story[story.len().saturating_sub(6)..];
        let when = format!("seed {seed}, round {round}, after {last:?}");
        expect_the_same(&here, &anew, &when, &now);
        let out = testing::layer_out_of_its_scroll_view(&scene);
        assert_eq!((out, torn_mask(&scene)), (None, None), "{when}");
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
