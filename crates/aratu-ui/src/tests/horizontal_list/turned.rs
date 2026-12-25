//! What a horizontal list has at `[x, y]`, one that goes down has at `[y, x]`, whatever happens to both.

use aratu_scene::Rect;

use crate::host::scrolling;
use crate::tests::marks::marks;
use crate::tests::seeds;
use crate::{
    Anchor, Element, ElementRef, Headless, Insets, Rgba, Signal, Spring, Transition, batch, column,
    element_ref, list, measured_list, on_cleanup, row, signal, variable_list,
};

const LENGTH: f32 = 300.0;
const BREADTH: f32 = 120.0;

struct Random(u32);

impl Random {
    fn below(&mut self, limit: usize) -> usize {
        self.0 = self.0.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (self.0 >> 16) as usize % limit
    }

    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.below(from.len())]
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Way {
    Across,
    Down,
}

impl Way {
    fn point(self, [along, beside]: [f32; 2]) -> [f32; 2] {
        match self {
            Self::Across => [along, beside],
            Self::Down => [beside, along],
        }
    }

    fn turn(self, [x, y, w, h]: [i64; 4]) -> [i64; 4] {
        match self {
            Self::Across => [x, y, w, h],
            Self::Down => [y, x, h, w],
        }
    }

    fn insets(self, [start, end]: [f32; 2]) -> Insets {
        match self {
            Self::Across => Insets {
                left: start,
                right: end,
                ..Insets::default()
            },
            Self::Down => Insets {
                top: start,
                bottom: end,
                ..Insets::default()
            },
        }
    }

    fn sized(self, element: Element, along: impl Fn() -> f32 + 'static) -> Element {
        match self {
            Self::Across => element.width(along),
            Self::Down => element.height(along),
        }
    }

    fn apart(self, list: Element, gap: Signal<f32>) -> Element {
        let other = move || gap.get() + 13.0;
        match self {
            Self::Across => list.column_gap(gap).row_gap(other),
            Self::Down => list.row_gap(gap).column_gap(other),
        }
    }

    fn holder(self) -> Element {
        match self {
            Self::Across => row(),
            Self::Down => column(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Rows {
    Alike,
    Known,
    Measured,
}

#[derive(Clone, Copy, Debug)]
struct Options {
    rows: Rows,
    sticks_to_end: bool,
    is_elastic: bool,
    is_paged: bool,
    is_animated: bool,
    has_kinds: bool,
    padding: [f32; 2],
    margins: [f32; 2],
    drawn_ahead: f32,
}

impl Options {
    fn random(random: &mut Random) -> Self {
        Self {
            rows: random.pick(&[Rows::Alike, Rows::Known, Rows::Measured]),
            sticks_to_end: random.below(3) == 0,
            is_elastic: random.below(2) == 0,
            is_paged: random.below(5) == 0,
            is_animated: random.below(2) == 0,
            has_kinds: random.below(3) == 0,
            padding: random.pick(&[[0.0, 0.0], [10.0, 25.0]]),
            margins: random.pick(&[[0.0, 0.0], [0.0, 0.0], [3.0, 6.0]]),
            drawn_ahead: random.pick(&[0.0, 0.0, 150.0]),
        }
    }
}

#[derive(Clone, Copy)]
struct Live {
    items: Signal<Vec<u32>>,
    anchor: Signal<Option<Anchor>>,
    position: Signal<f64>,
    length: Signal<f32>,
    gap: Signal<f32>,
    covered: Signal<[f32; 2]>,
    near: [Signal<bool>; 2],
    pull: Signal<f32>,
    cells: Signal<Vec<(Signal<usize>, ElementRef)>>,
}

impl Live {
    fn new() -> Self {
        Self {
            items: signal((0..40).collect()),
            anchor: signal(None),
            position: signal(0.0),
            length: signal(LENGTH),
            gap: signal(0.0),
            covered: signal([0.0; 2]),
            near: [signal(false), signal(false)],
            pull: signal(0.0),
            cells: signal(Vec::new()),
        }
    }
}

fn length_of(item: u32) -> f32 {
    30.0 + (item % 4) as f32 * 17.5
}

fn color_of(item: u32) -> Rgba {
    Rgba::hex(0x20_0000 + item * 7)
}

fn content(way: Way, options: Options, item: impl Fn() -> u32 + Copy + 'static) -> Element {
    let [left, top] = way.point([4.0, 9.0]);
    let mark = row().absolute().left(left).top(top).size(6.0, 6.0);
    let shown = way.sized(row(), move || length_of(item()));
    let shown = shown.child(mark.background(Rgba::WHITE));
    let cell = way.holder().background(move || color_of(item()));
    let cell = cell.margin_edges(way.insets(options.margins));
    let cell = match options.rows {
        Rows::Measured => cell.child(shown),
        Rows::Alike | Rows::Known => cell.child(row().child(shown).hidden(true)),
    };
    if options.is_animated {
        let aside = Transition::fade().offset(way.point([12.0, 5.0]));
        cell.animate_layout(Spring::default()).transition(aside)
    } else {
        cell
    }
}

fn rows(way: Way, options: Options, live: Live) -> Element {
    let items = live.items;
    let item = move |index: usize| items.with(|items| items.get(index).copied().unwrap_or(0));
    let build = move |index: Signal<usize>| {
        let cell = element_ref();
        live.cells.update(|cells| cells.push((index, cell)));
        on_cleanup(move || {
            live.cells
                .update(|cells| cells.retain(|(of, _)| *of != index));
        });
        content(way, options, move || item(index.get())).reference(cell)
    };
    let count = move || items.with(Vec::len);
    let lengths = move || items.with(|items| items.iter().map(|item| length_of(*item)).collect());
    let list = match options.rows {
        Rows::Alike => list(count, 41.0, build),
        Rows::Known => variable_list(lengths, build),
        Rows::Measured => measured_list(count, 50.0, build),
    };
    let list = if way == Way::Across {
        list.horizontal()
    } else {
        list
    };
    let list = way.sized(list, move || live.length.get());
    let list = if options.sticks_to_end {
        list.stick_to_end()
    } else {
        list
    };
    let list = if options.is_paged { list.paged() } else { list };
    let list = if options.has_kinds {
        list.kinds(move |index| item(index) % 3)
    } else {
        list
    };
    way.apart(list, live.gap)
        .keys(item)
        .shrink(0.0)
        .padding_edges(way.insets(options.padding))
        .content_insets(move || way.insets(live.covered.get()))
        .overscroll(options.is_elastic)
        .anchored(live.anchor)
        .position(live.position)
        .near_start(20.0, live.near[0])
        .near_end(20.0, live.near[1])
        .pull(live.pull)
}

fn change(live: Live, random: &mut Random, next: &mut u32) -> &'static str {
    let mut items = live.items.get_untracked();
    match random.below(12) {
        0 | 1 => {
            let at = random.below(items.len() + 1);
            let many = random.pick(&[1, 3, 30]);
            drop(items.splice(at..at, *next..*next + many));
            *next += many;
            live.items.set(items);
            "more"
        }
        2 if !items.is_empty() => {
            let first = random.below(items.len());
            let last = (first + random.below(9)).min(items.len());
            drop(items.drain(first..last));
            live.items.set(items);
            "less"
        }
        3 if !items.is_empty() => {
            let at = random.below(items.len());
            items[at..].reverse();
            live.items.set(items);
            "turn around"
        }
        4 => {
            live.items.set((0..random.below(5) as u32).collect());
            "few"
        }
        5 => {
            let at = random.pick(&[0.0, 0.5, 1.0]);
            let row = random.below(items.len() + 2);
            live.anchor.set(Some(Anchor { row, at }));
            "anchor"
        }
        6 => {
            let to = f64::from(random.below(9_000) as u32) / 4.0;
            live.position.set(to);
            "position"
        }
        7 => {
            live.length.set(random.pick(&[90.0, 201.5, LENGTH]));
            "length"
        }
        8 => {
            live.gap.set(random.pick(&[0.0, 6.0, 7.5]));
            "gap"
        }
        9 => {
            live.covered
                .set(random.pick(&[[0.0; 2], [44.0, 0.0], [20.0, 31.0]]));
            "covered"
        }
        _ => "nothing",
    }
}

fn touch(app: &mut Headless, way: Way, random: &mut Random) -> &'static str {
    match random.below(4) {
        0 => {
            let from = way.point([150.0, 60.0]);
            let [across, down] = way.point([random.below(400) as f32 - 199.5, 0.0]);
            scrolling::scroll_at(app.scene(), from[0], from[1], across, down);
            "wheel"
        }
        1 | 2 => {
            let from = 40.0 + random.below(220) as f32;
            let to = random.below(300) as f32;
            let seconds = random.pick(&[0.05, 0.2, 0.6]);
            app.drag(way.point([from, 60.0]), way.point([to, 66.5]), seconds);
            "drag"
        }
        _ => "no finger",
    }
}

type Seen = (
    Vec<([i64; 4], [i64; 4], i64, i64)>,
    [i64; 4],
    Vec<Option<[i64; 4]>>,
);

fn seen(app: &Headless, way: Way, live: Live) -> Seen {
    let marks = marks(app.scene(), false).into_iter().map(|mark| {
        let [_, x, y, w, h, color, .., opacity, _] = mark.look;
        (way.turn(mark.part), way.turn([x, y, w, h]), color, opacity)
    });
    let mut marks = marks.collect::<Vec<_>>();
    marks.sort_unstable();
    let told = [
        (live.position.get_untracked() * 32.0).round() as i64,
        i64::from(live.near[0].get_untracked()),
        i64::from(live.near[1].get_untracked()),
        (live.pull.get_untracked() * 32.0).round() as i64,
    ];
    let frame = |(_, cell): &(Signal<usize>, ElementRef)| {
        let Rect { x, y, w, h } = cell.node()?.frame()?;
        Some(way.turn([x, y, w, h].map(|side| (side * 32.0).round() as i64)))
    };
    let frames = live
        .cells
        .with_untracked(|cells| cells.iter().map(frame).collect());
    (marks, told, frames)
}

fn story(seed: u32, way: Way) -> Vec<(String, Seen)> {
    let mut random = Random(seed);
    let options = Options::random(&mut random);
    let (live, mut next) = (Live::new(), 40);
    let [width, height] = way.point([LENGTH, BREADTH]);
    let mut app = Headless::new(width, height, 2.0, || {
        way.holder().fill().child(rows(way, options, live))
    });
    app.set_drawn_ahead(way.point([options.drawn_ahead, 0.0]));
    let mut story = vec![(format!("{options:?}"), seen(&app, way, live))];
    for _ in 0..14 {
        let mut acts = vec![touch(&mut app, way, &mut random)];
        batch(|| {
            for _ in 0..random.below(3) {
                acts.push(change(live, &mut random, &mut next));
            }
        });
        app.advance(random.pick(&[0.0, 0.03, 0.2]));
        story.push((format!("{acts:?}"), seen(&app, way, live)));
        if random.below(2) == 0 {
            app.settle();
            story.push(("rest".into(), seen(&app, way, live)));
        }
    }
    story
}

#[test]
fn a_horizontal_list_does_what_one_that_goes_down_does() {
    let mut scrolled = 0;
    for seed in seeds(120) {
        let (across, down) = (story(seed, Way::Across), story(seed, Way::Down));
        for (at, (across, down)) in across.iter().zip(&down).enumerate() {
            let is_same = across.1 == down.1;
            let acts = || story(seed, Way::Down).into_iter().map(|(act, _)| act);
            let acts = || acts().take(at + 1).collect::<Vec<_>>().join("\n");
            assert!(
                is_same,
                "seed {seed}, step {at}\n{}\n{across:?}\n{down:?}",
                acts()
            );
            scrolled += usize::from(across.1.1[0] != 0);
        }
    }
    assert!(scrolled > 200, "it scrolled in {scrolled} of them");
}
