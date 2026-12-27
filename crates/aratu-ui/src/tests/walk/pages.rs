//! The app that is walked through: two tabs, each with a stack of screens, and a sheet over all.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::{Arc, OnceLock};

use aratu_image::encode_png;
use aratu_scene::{Image, Rect};
use aratu_shell::Preferences;

use crate::canvas::{Path, canvas};
use crate::{
    Curve, Element, Fit, ImageSource, ImageState, Insets, Memo, Rgba, Section, SectionRow, Signal,
    Spring, Stack, StackTransition, Transition, column, horizontal_scroll, image, light_dark, list,
    list_of, one_of, overlay, row, safe_area, scroll, section_list, show, signal, sprung, stack,
    tabs, text, text_area, text_input, unowned,
};

pub(super) const TABS: usize = 2;

// Keys of positions that are not those of a screen.
const SHEET: u32 = 1_000_000;
const SHELVES: u32 = 2_000_000;
const ACROSS: u32 = 3_000_000;

const COLORS: [Rgba; 4] = [
    Rgba::rgb(255, 0, 0),
    Rgba::rgb(0, 160, 0),
    Rgba::rgb(0, 0, 255),
    Rgba::rgb(40, 40, 40),
];

thread_local! {
    static PHOTO: Image = Image::new(6, 3, vec![180; 72]).expect("a valid size");
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Place {
    pub(super) window: [f32; 2],
    pub(super) scale: f32,
    pub(super) letters: f32,
    pub(super) preferences: Preferences,
    pub(super) bars: Insets,
    pub(super) tab: usize,
    pub(super) has_seen_both_tabs: bool,
    pub(super) open: [Vec<u32>; TABS],
    pub(super) sheet: Option<u32>,
    pub(super) is_busy: bool,
    pub(super) is_dark: bool,
    pub(super) is_mirrored: bool,
    pub(super) items: Vec<u32>,
    pub(super) words: String,
    pub(super) scrolled: BTreeMap<u32, f64>,
    pub(super) change: usize,
}

impl Place {
    fn first_tab(&self) -> usize {
        if self.has_seen_both_tabs {
            1 - self.tab
        } else {
            self.tab
        }
    }

    pub(super) fn first(change: usize, is_mirrored: bool) -> Self {
        Self {
            window: [300.0, 500.0],
            scale: 2.0,
            letters: 1.0,
            preferences: Preferences::NONE,
            bars: Insets::default(),
            tab: 0,
            has_seen_both_tabs: false,
            open: [vec![0], vec![1]],
            sheet: None,
            is_busy: false,
            is_dark: false,
            is_mirrored,
            items: (0..6).collect(),
            words: "a field".into(),
            scrolled: BTreeMap::new(),
            change,
        }
    }
}

#[derive(Clone)]
pub(super) struct App {
    pub(super) tab: Signal<usize>,
    pub(super) stacks: [Stack<u32>; TABS],
    pub(super) sheet: Signal<Option<u32>>,
    pub(super) is_busy: Signal<bool>,
    pub(super) items: Signal<Vec<u32>>,
    pub(super) words: Signal<String>,
    positions: Rc<RefCell<BTreeMap<u32, Signal<f64>>>>,
}

fn change_of_screens(at: usize) -> StackTransition {
    match at {
        0 => StackTransition::slide(),
        1 => StackTransition::fade().enter(0.3, Curve::EASE_OUT),
        2 => StackTransition::slide()
            .exit(0.2, Curve::LINEAR)
            .enters_in_front(),
        _ => {
            let ahead = Transition::fade().scale(0.8);
            StackTransition::new(ahead, Transition::still().offset([0.0, 9.0]))
        }
    }
}

impl App {
    pub(super) fn at(place: &Place) -> Self {
        let open = |screens: &Vec<u32>| {
            let (first, others) = screens.split_first().expect("the first screen");
            let stack = Stack::with_screens(*first, others.iter().copied());
            let change = change_of_screens(place.change);
            stack.swipe_back(true).transition(change)
        };
        let positions = place.scrolled.iter();
        let positions = positions.map(|(screen, at)| (*screen, unowned(|| signal(*at))));
        Self {
            tab: signal(place.first_tab()),
            stacks: [&place.open[0], &place.open[1]].map(open),
            sheet: signal(place.sheet),
            is_busy: signal(place.is_busy),
            items: signal(place.items.clone()),
            words: signal(place.words.clone()),
            positions: Rc::new(RefCell::new(positions.collect())),
        }
    }

    pub(super) fn position(&self, key: u32) -> Signal<f64> {
        let mut positions = self.positions.borrow_mut();
        *(positions.entry(key)).or_insert_with(|| unowned(|| signal(0.0)))
    }

    pub(super) fn scrolled(&self) -> BTreeMap<u32, f64> {
        let positions = self.positions.borrow();
        let positions = positions.iter();
        positions
            .map(|(screen, at)| (*screen, at.get_untracked()))
            .collect()
    }

    pub(super) fn root(&self) -> Element {
        let (app, chosen) = (self.clone(), self.position(SHEET));
        let sheet = self.sheet;
        let screens = tabs(self.tab, TABS, move |tab| {
            let shown = app.clone();
            stack(app.stacks[tab], move |screen| page(screen, &shown))
        });
        let content = move || sheet_over(sheet, chosen);
        let over = overlay(move || sheet.get().is_some(), content);
        column()
            .fill()
            .padding_edges(safe_area)
            .child(screens)
            .child(over)
    }
}

fn sheet_over(sheet: Signal<Option<u32>>, position: Signal<f64>) -> Element {
    let choice = |at: Signal<usize>| text(move || format!("choice {}", at.get()));
    let choices = list(30, 20.0, choice).height(60.0).position(position);
    let number = move || sheet.get().unwrap_or_default();
    let color = move || COLORS[number() as usize % 4];
    let mark = row().size(24.0, 24.0).background(COLORS[1]);
    let mark = mark.on_tap(move || sheet.set(None));
    column()
        .absolute()
        .left(20.0)
        .right(20.0)
        .bottom(0.0)
        .height(150.0)
        .padding(8.0)
        .background(color)
        .radius(12.0)
        .transition(Transition::fade().slide([0.0, 1.0]))
        .child(text(move || format!("sheet {}", number())))
        .child(mark.shared_element(|| 0, Spring::default()))
        .child(choices)
}

fn page(screen: u32, app: &App) -> Element {
    let color = COLORS[screen as usize % 4];
    let photo = row()
        .size(30.0, 30.0)
        .background(COLORS[(screen as usize + 1) % 4]);
    let photo = photo.shared_element(move || u64::from(screen) / 2 % 3, Spring::default());
    let title = text(format!("page {screen}")).font_size(20.0).grow(1.0);
    let bar = row().height(44.0).shrink(0.0).gap(6.0);
    let bar = if screen.is_multiple_of(2) {
        bar.child(title).child(photo)
    } else {
        bar.child(photo).child(title)
    };
    let content = match screen % 14 {
        0 => long_page(app.position(screen)),
        1 => list(60, 30.0, line).position(app.position(screen)),
        2 => folded_items(app).position(app.position(screen)),
        3 => cards(app),
        4 => shelves(screen, app),
        5 => rows_to_reorder(app).position(app.position(screen)),
        6 => sections().position(app.position(screen)),
        7 => photos().position(app.position(screen)),
        8 => drawing(app),
        9 => busy_page(screen, app),
        10 => chat(app).position(app.position(screen)),
        11 => table()
            .position(app.position(screen))
            .position_across(app.position(ACROSS + screen)),
        12 => turned(app).position(app.position(screen)),
        _ => pulled(app).position(app.position(screen)),
    };
    let page = column().fill().child(bar).child(content.flex(1.0));
    if screen.is_multiple_of(3) {
        page
    } else {
        page.background(color)
    }
}

fn line(at: Signal<usize>) -> Element {
    let words = text(move || format!("row {}", at.get())).font_size(12.0);
    row().background(move || COLORS[at.get() % 4]).child(words)
}

fn long_page(position: Signal<f64>) -> Element {
    let part = |at: usize| {
        let words = text(["the crab", "goes", "sideways again and again"][at % 3]);
        let part = row().shrink(0.0).padding(4.0).child(words);
        match at % 4 {
            0 => part.background(COLORS[at % 3]).radius(5.0),
            1 => part
                .opacity(0.5)
                .child(row().size(9.0, 9.0).background(COLORS[0])),
            2 => part.offset([6.0, 0.0]).border(1.0, COLORS[1]),
            _ => part.clip().height(18.0).background(COLORS[2]),
        }
    };
    let page = scroll().scroll_indicator(COLORS[3]).position(position);
    page.children((0..40).map(part))
}

fn rows_to_reorder(app: &App) -> Element {
    let items = app.items;
    let row = |item: Signal<u32>| {
        let words = text(move || format!("row {}", item.get())).font_size(11.0);
        let color = move || COLORS[item.get() as usize % 4];
        row().height(30.0).background(color).child(words)
    };
    list_of(items, |item| *item, row).reorderable(move |from, to| items.move_item(from, to))
}

fn folded_items(app: &App) -> Element {
    let items = app.items;
    scroll().gap(3.0).each(
        move || items.get(),
        |item| *item,
        |item| {
            let words = text(move || format!("item {}", item.get())).font_size(11.0);
            let item = item.get_untracked();
            let color = COLORS[item as usize % 4];
            let height = 20.0 + (item % 3) as f32 * 9.0;
            let row = row().height(height).shrink(0.0).background(color);
            row.child(words).folding(Spring::default())
        },
    )
}

fn cards(app: &App) -> Element {
    let is_busy = app.is_busy;
    let photo = || image(PHOTO.with(Image::clone)).size(60.0, 40.0);
    let tint = move || if is_busy.get() { COLORS[0] } else { COLORS[2] };
    let shape = column()
        .fill()
        .padding(7.0)
        .child(row().fill().radius(9.0).background(tint));
    let badge = row()
        .absolute()
        .right(2.0)
        .top(3.0)
        .size(9.0, 9.0)
        .background(COLORS[0]);
    let masked = column()
        .size(80.0, 50.0)
        .background(COLORS[3])
        .child(text("masked"));
    column()
        .gap(5.0)
        .child(photo().tint(tint))
        .child(photo().fit(Fit::Contain).clip().child(badge))
        .child(masked.mask(shape))
        .child(text_input(app.words).width(90.0))
        .child(
            text_area(app.words)
                .max_lines(3)
                .width(120.0)
                .background(COLORS[3]),
        )
}

fn shelves(screen: u32, app: &App) -> Element {
    let shelf = |shelf: usize| {
        let position = app.position(SHELVES + screen * 100 + shelf as u32);
        let card = move |at: usize| {
            let card = column()
                .size(50.0, 40.0)
                .shrink(0.0)
                .background(COLORS[(shelf + at) % 4]);
            card.child(text(at).font_size(9.0))
        };
        let cards = horizontal_scroll().height(44.0).shrink(0.0).gap(4.0);
        cards.position(position).children((0..20).map(card))
    };
    let page = scroll().gap(6.0).position(app.position(screen));
    page.children((0..15).map(shelf))
}

fn busy_page(screen: u32, app: &App) -> Element {
    let is_busy = app.is_busy;
    let place = move || {
        let bubble = row().absolute().left((screen % 7 * 40) as f32).top(50.0);
        bubble
            .size(30.0, 14.0)
            .background(COLORS[1])
            .transition(Transition::fade())
    };
    let late = || {
        let late = row().height(30.0).background(COLORS[2]).child(text("late"));
        late.transition(Transition::fade().height_fraction(0.0))
    };
    let button = row()
        .height(24.0)
        .background(COLORS[1])
        .child(text("button"));
    let button = button.on_tap(move || is_busy.toggle());
    column()
        .gap(4.0)
        .child(button.disabled(is_busy))
        .child(show(is_busy, late))
        .child(
            row()
                .height(20.0)
                .background(COLORS[0])
                .animate_layout(Spring::default()),
        )
        .child(overlay(is_busy, place))
}

fn sections() -> Element {
    let sections = (0..8).map(|at| Section {
        header_height: 22.0,
        row_heights: vec![18.0 + at as f32; 4],
    });
    let line = |entry: Memo<SectionRow>| {
        let words = move || match entry.get() {
            SectionRow::Header { section } => format!("part {section}"),
            SectionRow::Item { section, index } => format!("{section}.{index}"),
        };
        let color = move || match entry.get() {
            SectionRow::Header { section } | SectionRow::Item { section, .. } => {
                COLORS[section % 4]
            }
        };
        let words = text(words).font_size(11.0);
        row().background(color).child(words)
    };
    section_list(sections, line).sticky_headers()
}

fn photo_file(at: usize) -> ImageSource {
    static FILES: OnceLock<[Arc<[u8]>; 2]> = OnceLock::new();
    let files = FILES.get_or_init(|| {
        [[60, 40], [30, 90]].map(|[width, height]| {
            let texels = vec![210; (width * height * 4) as usize];
            let photo = Image::new(width, height, texels).expect("a valid size");
            Arc::from(encode_png(&photo))
        })
    });
    match at {
        3 => ImageSource::Static(b"no image"),
        _ => ImageSource::Bytes(Arc::clone(&files[at % 2])),
    }
}

fn photos() -> Element {
    let photo = |at: usize| {
        let state = signal(ImageState::Loading);
        let says = move |what: ImageState, words: &'static str| {
            show(move || state.get() == what, move || text(words))
        };
        let photo = image(photo_file(at)).fit(Fit::Contain).image_state(state);
        let photo = photo.fill().child(says(ImageState::Loading, "it comes"));
        let photo = photo.child(says(ImageState::Failed, "it did not come"));
        column().width_fraction(1.0).shrink(0.0).child(photo)
    };
    let pages = horizontal_scroll().paged();
    pages.children((0..5).map(photo))
}

fn drawing(app: &App) -> Element {
    let (words, is_busy) = (app.words, app.is_busy);
    let canvas = canvas(move |canvas| {
        let [width, height] = canvas.size();
        let ink = if is_busy.get() { COLORS[0] } else { COLORS[2] };
        let part = Rect::new(0.0, 0.0, width / 2.0, height);
        canvas.fill(&Path::rect(part), ink);
        canvas.text(words.get(), [4.0, height / 2.0], 12.0, COLORS[3]);
    });
    column().child(canvas.height(120.0))
}

// Its rows go on under the bars of the system.
fn chat(app: &App) -> Element {
    let items = app.items;
    let id = move |at: usize| {
        let item = items.with(|items| items.get(at / 7).copied());
        item.unwrap_or_default() as usize * 7 + at % 7
    };
    let line = move |at: Signal<usize>| {
        let words = text(move || format!("line {}", id(at.get()))).font_size(11.0);
        let color = move || light_dark(COLORS[id(at.get()) % 4], Rgba::BLACK)();
        row().background(color).child(words)
    };
    let lines = list(move || items.with(Vec::len) * 7, 26.0, line);
    lines.keys(id).stick_to_end().content_insets(safe_area)
}

fn table() -> Element {
    let cell = |at: usize| {
        let cell = row().size(70.0, 24.0).shrink(0.0);
        let cell = cell.background(light_dark(COLORS[at % 4], COLORS[at / 9 % 4]));
        cell.child(text(at).font_size(9.0))
    };
    let line = move |line: usize| {
        let cells = (0..9).map(move |across| cell(line * 9 + across));
        row().shrink(0.0).gap(3.0).children(cells)
    };
    let table = scroll().both_ways().scroll_indicator(COLORS[3]);
    let table = table.scroll_indicator_across(COLORS[1]);
    table.children((0..30).map(line))
}

fn turned(app: &App) -> Element {
    let is_busy = app.is_busy;
    let to = move |most: f32| {
        let most = move || if is_busy.get() { most } else { 0.0 };
        sprung(most, Spring::default())
    };
    let card = |at: usize| {
        let photo = image(PHOTO.with(Image::clone)).size(30.0, 15.0);
        let card = column().size(90.0, 44.0).shrink(0.0).radius(6.0).clip();
        let card = card.background(COLORS[at]).child(photo);
        card.child(text("turned and grown").font_size(11.0))
    };
    let (turn, by, aside, faded) = (to(1.5), to(0.7), to(1.2), to(0.6));
    let part = move || if is_busy.get() { "one" } else { "another" };
    let other = move |part: &'static str| card(part.len() % 4).child(text(part));
    scroll()
        .gap(24.0)
        .padding(20.0)
        .child(card(0).rotation(turn))
        .child(card(1).scale(move || 1.0 + by.get()))
        .child(card(2).slide(move || [aside.get(), 0.0]))
        .child(card(3).opacity(move || 1.0 - faded.get()))
        .child(
            column()
                .size(120.0, 60.0)
                .shrink(0.0)
                .child(one_of(part, other)),
        )
        .child(card(1).animate_layout(Spring::default()))
}

fn pulled(app: &App) -> Element {
    let (distance, is_busy) = (signal(0.0), app.is_busy);
    let words = text(move || format!("held by {}", distance.get()));
    let head = row().shrink(0.0).background(COLORS[2]).child(words);
    let head = head.height(move || 12.0 + distance.get());
    let line = |at: usize| row().height(40.0).shrink(0.0).background(COLORS[at % 4]);
    let page = scroll().pull(distance).overscroll(true);
    let page = page.scroll_locked(is_busy).child(head);
    page.children((0..20).map(line))
}
