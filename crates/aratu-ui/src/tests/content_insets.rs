//! Content that rests inside of the edges of a scroll element, under a header and over a tab bar.

use std::cell::Cell;
use std::rc::Rc;

use aratu_scene::{Rect, Scene};
use aratu_shell::AccessAction;

use crate::host::{access, flush, mounting, testing};
use crate::{
    Element, Headless, Insets, Section, SectionRow, Signal, column, effect, fling,
    horizontal_scroll, list, measured_list, one_of, row, scroll, section_list, signal, text,
    text_input,
};

const VIEW: f32 = 300.0;
const LINE: f32 = 40.0;
const HEADER: f32 = 50.0;
const TABS: f32 = 30.0;
const BARS: Insets = Insets {
    top: HEADER,
    bottom: TABS,
    left: 0.0,
    right: 0.0,
};

fn lines(count: usize) -> impl Iterator<Item = Element> {
    (0..count).map(|at| {
        let line = row().height(LINE).shrink(0.0);
        line.child(text(format!("line {at}")).line_height(LINE))
    })
}

fn open(content: impl FnOnce() -> Element) -> Headless {
    let mut app = Headless::new(200.0, VIEW, 1.0, content);
    app.settle();
    app
}

fn top_of(app: &Headless, label: &str) -> f32 {
    app.find(label).expect("it is in sight").frame[1]
}

#[test]
fn content_rests_past_the_header_and_before_the_tabs() {
    let position = signal(0.0);
    let page = scroll().fill().content_insets(BARS).position(position);
    let mut app = open(|| page.children(lines(20)));
    assert_eq!(position.get(), f64::from(-HEADER));
    assert_eq!(top_of(&app, "line 0"), HEADER);

    position.set(10_000.0);
    app.settle();
    assert_eq!(position.get(), f64::from(20.0 * LINE + TABS - VIEW));
    assert_eq!(top_of(&app, "line 19") + LINE, VIEW - TABS);

    position.set(-10_000.0);
    app.settle();
    assert_eq!(position.get(), f64::from(-HEADER));
}

#[test]
fn content_scrolls_only_if_it_goes_under_a_bar() {
    let end_of = |count: usize| {
        let position = signal(0.0);
        let page = scroll().fill().content_insets(BARS).position(position);
        let mut app = open(|| page.children(lines(count)));
        position.set(10_000.0);
        app.settle();
        position.get()
    };
    assert_eq!(end_of(5), f64::from(-HEADER), "it fits between the bars");
    let left = 7.0 * LINE + HEADER + TABS - VIEW;
    assert_eq!(
        end_of(7),
        f64::from(left - HEADER),
        "it fits in the view only"
    );
}

#[test]
fn bars_that_change_move_the_content_only_at_its_start_and_lay_nothing_out() {
    let (position, header) = (signal(0.0), signal(HEADER));
    let mut scene = Scene::new();
    let bars = move || Insets {
        top: header.get(),
        ..BARS
    };
    let page = scroll().fill().content_insets(bars).position(position);
    mounting::mount(&mut scene, page.children(lines(20)));
    let mut flush = || flush::flush(&mut scene, 200.0, VIEW, 1.0);
    flush();
    flush();
    header.set(80.0);
    assert_eq!((flush(), position.get()), (0, -80.0));
    header.set(20.0);
    assert_eq!((flush(), position.get()), (0, -20.0));
    position.set(35.0);
    flush();
    header.set(90.0);
    assert_eq!((flush(), position.get()), (0, 35.0));
}

#[test]
fn a_position_of_zero_is_the_start_at_first_and_under_the_header_later() {
    for (at_first, expected) in [(0.0, -50.0), (120.0, 120.0), (-20.0, -20.0)] {
        let position = signal(at_first);
        let page = scroll().fill().content_insets(BARS).position(position);
        let mut app = open(|| page.children(lines(20)));
        assert_eq!(position.get(), expected);
        position.set(0.0);
        app.settle();
        assert_eq!((position.get(), top_of(&app, "line 0")), (0.0, 0.0));
    }
}

#[test]
fn a_list_shows_the_rows_that_are_under_the_bars() {
    let position = signal(0.0);
    let row_of = |index: Signal<usize>| row().child(text(move || format!("line {}", index.get())));
    let page = list(1_000, LINE, row_of).fill().content_insets(BARS);
    let mut app = open(|| page.position(position));
    assert_eq!(top_of(&app, "line 0"), HEADER);
    position.set(400.0);
    app.settle();
    let mounted = testing::mounted_rows();
    assert!((10..18).all(|row| mounted.contains(&row)), "{mounted:?}");
    position.set(1e9);
    app.settle();
    assert_eq!(top_of(&app, "line 999") + LINE, VIEW - TABS);
}

#[test]
fn the_header_of_a_section_stays_right_under_the_bar() {
    let position = signal(0.0);
    let sections = (0..30).map(|_| Section {
        header_height: 20.0,
        row_heights: vec![30.0; 5],
    });
    let page = section_list(sections, |entry| {
        text(move || match entry.get() {
            SectionRow::Header { section } => format!("section {section}"),
            SectionRow::Item { section, index } => format!("{section}.{index}"),
        })
    });
    let page = page.sticky_headers().fill().content_insets(BARS);
    let mut app = open(|| page.position(position));
    let header_at = |app: &Headless, name: &str| {
        let read = app.elements().into_iter();
        let tops = read
            .filter(|read| read.label == name)
            .map(|read| read.frame[1]);
        tops.fold(f32::MIN, f32::max)
    };
    assert_eq!(header_at(&app, "section 0"), HEADER);
    position.set(60.0);
    app.settle();
    assert_eq!(header_at(&app, "section 0"), HEADER);
    position.set(170.0 - f64::from(HEADER) - 5.0);
    app.settle();
    assert_eq!(header_at(&app, "section 0"), HEADER - 15.0, "pushed away");
    assert_eq!(header_at(&app, "section 1"), HEADER + 5.0);
    position.set(170.0 - f64::from(HEADER) + 5.0);
    app.settle();
    assert_eq!(header_at(&app, "section 0"), HEADER - 25.0, "under the bar");
    assert_eq!(header_at(&app, "section 1"), HEADER);
}

#[test]
fn a_row_that_comes_above_shows_only_if_the_list_is_at_its_start() {
    for (at_first, moved) in [(-50.0, LINE), (-20.0, 0.0)] {
        let items = signal((1..60).collect::<Vec<u32>>());
        let item_at = move |index: usize| items.with(|items| items[index]);
        let row_of = move |index: Signal<usize>| {
            row().child(text(move || format!("line {}", item_at(index.get()))))
        };
        let rows = list(move || items.with(Vec::len), LINE, row_of).keys(item_at);
        let rows = rows.fill().content_insets(BARS).position(signal(at_first));
        let mut app = open(|| rows);
        let before = top_of(&app, "line 3");
        items.update(|items| items.insert(0, 0));
        app.settle();
        assert_eq!(top_of(&app, "line 3"), before + moved, "from {at_first}");
    }
}

#[test]
fn a_finger_pulls_the_content_from_where_it_rests() {
    for is_elastic in [false, true] {
        let pulled = |bars: Insets| {
            let (position, pull) = (signal(0.0), signal(0.0));
            let page = scroll().fill().content_insets(bars).overscroll(is_elastic);
            let page = page.position(position).pull(pull).children(lines(20));
            let mut app = open(|| page);
            app.press([100.0, 100.0]);
            app.move_finger([100.0, 115.0], 0.02);
            app.move_finger([100.0, 155.0], 0.04);
            let pulled = pull.get();
            assert_eq!(position.get(), f64::from(-bars.top));
            app.lift();
            app.settle();
            assert_eq!(position.get(), f64::from(-bars.top));
            pulled
        };
        let with_bars = pulled(BARS);
        assert!(with_bars > 0.0);
        assert_eq!(with_bars, pulled(Insets::all(0.0)));
    }
}

#[test]
fn content_that_is_pulled_follows_a_new_position_at_once() {
    let position = signal(0.0);
    let page = scroll().fill().content_insets(BARS).overscroll(true);
    let mut app = open(|| page.position(position).children(lines(20)));
    app.press([100.0, 100.0]);
    app.move_finger([100.0, 115.0], 0.02);
    app.move_finger([100.0, 155.0], 0.04);
    app.lift();
    assert!(top_of(&app, "line 0") > HEADER);
    position.set(-20.0);
    app.advance(0.01);
    assert_eq!(top_of(&app, "line 0"), 20.0);
}

#[test]
fn a_throw_to_the_start_takes_as_long_as_with_no_bars() {
    let frames_with = |bars: Insets| {
        let start = f64::from(-bars.top);
        let position = signal(start + 100.0);
        let page = scroll().fill().content_insets(bars).overscroll(false);
        let mut scene = Scene::new();
        let page = page.position(position).children(lines(20));
        mounting::mount(&mut scene, page);
        flush::flush(&mut scene, 200.0, VIEW, 1.0);
        fling(position, -2_000.0);
        let mut frames = 1;
        while testing::coast(1.0 / 60.0) {
            flush::flush(&mut scene, 200.0, VIEW, 1.0);
            frames += 1;
        }
        flush::flush(&mut scene, 200.0, VIEW, 1.0);
        assert_eq!(position.get(), start);
        frames
    };
    assert_eq!(frames_with(BARS), frames_with(Insets::all(0.0)));
}

#[test]
fn a_page_moves_once_the_list_inside_of_it_is_at_rest() {
    for (at_first, moves_page) in [(-20.0, false), (-50.0, true)] {
        let (inner, outer) = (signal(at_first), signal(100.0));
        let rows = scroll().height(VIEW).shrink(0.0).content_insets(BARS);
        let rows = rows.position(inner).children(lines(20));
        let page = scroll().fill().position(outer).child(rows);
        let mut app = open(|| page.children(lines(10)));
        app.press([100.0, 100.0]);
        app.move_finger([100.0, 115.0], 0.02);
        app.move_finger([100.0, 135.0], 0.04);
        assert_eq!(outer.get() < 100.0, moves_page, "from {at_first}");
        assert_eq!(inner.get() < at_first, !moves_page);
        app.lift();
    }
}

#[test]
fn the_ends_are_near_where_the_content_rests() {
    let (position, starts, ends) = (signal(0.0), signal(false), signal(false));
    let page = scroll().fill().content_insets(BARS).position(position);
    let page = page.near_start(5.0, starts).near_end(5.0, ends);
    let mut app = open(|| page.children(lines(20)));
    let mut near_at = |to: f64| {
        position.set(to);
        app.settle();
        [starts.get(), ends.get()]
    };
    assert_eq!(near_at(-50.0), [true, false]);
    assert_eq!(near_at(-44.0), [false, false]);
    assert_eq!(near_at(524.0), [false, false]);
    assert_eq!(near_at(530.0), [false, true]);
}

#[test]
fn what_sticks_to_the_end_goes_up_with_the_bar_at_the_bottom() {
    let bottom = signal(TABS);
    let bars = move || Insets::bottom(bottom.get()) + Insets::top(HEADER);
    let page = scroll().fill().content_insets(bars).stick_to_end();
    let mut app = open(|| page.children(lines(20)));
    assert_eq!(top_of(&app, "line 19") + LINE, VIEW - TABS);
    bottom.set(130.0);
    app.settle();
    assert_eq!(top_of(&app, "line 19") + LINE, VIEW - 130.0);
    bottom.set(0.0);
    app.settle();
    assert_eq!(top_of(&app, "line 19") + LINE, VIEW);
}

#[test]
fn what_is_right_above_the_bottom_bar_stays_there_in_a_list_that_sticks_to_its_end() {
    let (position, bottom) = (signal(0.0), signal(TABS));
    let bars = move || Insets::bottom(bottom.get());
    let page = scroll().fill().content_insets(bars).stick_to_end();
    let mut app = open(|| page.position(position).children(lines(20)));
    position.set(200.0);
    app.settle();
    for (tall, expected) in [(130.0, 300.0), (TABS, 200.0)] {
        bottom.set(tall);
        app.settle();
        assert_eq!(position.get(), expected);
    }
}

#[test]
fn a_header_that_grows_does_not_take_a_list_from_its_end() {
    let (count, header) = (signal(3), signal(HEADER));
    let row_of = |index: Signal<usize>| text(move || format!("line {}", index.get()));
    let rows = list(move || count.get(), LINE, row_of).fill();
    let rows = rows.content_insets(move || Insets::top(header.get()));
    let mut app = open(|| rows.stick_to_end());
    assert_eq!(top_of(&app, "line 2") + LINE, VIEW, "they all fit");
    header.set(90.0);
    app.settle();
    count.set(20);
    app.settle();
    assert_eq!(top_of(&app, "line 19") + LINE, VIEW);
}

fn sticky_scroll(count: usize) -> Element {
    scroll().children(lines(count))
}

fn sticky_rows(count: usize) -> Element {
    let row_of = |index: Signal<usize>| text(move || format!("line {}", index.get()));
    list(move || count, LINE, row_of)
}

#[test]
fn a_few_lines_at_the_end_go_under_no_bar() {
    let bars = [
        Insets::bottom(100.0),
        Insets::top(HEADER),
        Insets::top(HEADER) + Insets::bottom(100.0),
    ];
    for (bars, open_at) in bars.into_iter().flat_map(|it| {
        [
            (it, sticky_scroll as fn(usize) -> Element),
            (it, sticky_rows),
        ]
    }) {
        for count in [1, 3] {
            let position = signal(0.0);
            let page = move || open_at(count).fill().content_insets(bars);
            let mut app = open(move || page().stick_to_end().position(position));
            let last = format!("line {}", count - 1);
            let end = position.get();
            assert_eq!(top_of(&app, &last) + LINE, VIEW - bars.bottom);
            for to in [-10_000.0, 10_000.0] {
                position.set(to);
                app.settle();
                assert_eq!(position.get(), end, "{count} lines with {bars:?}");
                assert_eq!(top_of(&app, &last) + LINE, VIEW - bars.bottom);
            }
        }
    }
}

#[test]
fn lines_at_the_end_scroll_as_far_as_a_bar_covers_them() {
    let bars = Insets::top(HEADER) + Insets::bottom(100.0);
    for build in [sticky_scroll, sticky_rows] {
        let position = signal(0.0);
        let page = move || build(4).fill().content_insets(bars);
        let mut app = open(move || page().stick_to_end().position(position));
        assert_eq!(top_of(&app, "line 3") + LINE, VIEW - 100.0);
        position.set(-10_000.0);
        app.settle();
        assert_eq!(top_of(&app, "line 0"), HEADER);
    }
}

#[test]
fn a_few_lines_at_the_end_follow_the_bar_and_the_lines_that_come() {
    let (count, bottom) = (signal(1), signal(TABS));
    let row_of = |index: Signal<usize>| text(move || format!("line {}", index.get()));
    let rows = list(move || count.get(), LINE, row_of).fill();
    let rows = rows.content_insets(move || Insets::bottom(bottom.get()));
    let mut app = open(|| rows.stick_to_end());
    for (lines, covered) in [(1, 130.0), (3, 130.0), (3, TABS), (20, TABS), (2, 130.0)] {
        count.set(lines);
        bottom.set(covered);
        app.settle();
        let last = format!("line {}", lines - 1);
        assert_eq!(top_of(&app, &last) + LINE, VIEW - covered, "{lines} lines");
    }
}

// The heights of rows that are measured add up to a little more or less than the pixels of a phone.
#[test]
fn a_few_lines_stay_at_the_end_on_the_pixels_of_each_phone() {
    let bars = Insets::top(47.3) + Insets::bottom(83.7);
    for (scale, tenths) in [1.0, 1.5, 2.625, 3.0]
        .into_iter()
        .flat_map(|scale| (0..40).map(move |tenths| (scale, tenths)))
    {
        let height = 17.0 + tenths as f32 / 10.0;
        let position = signal(0.0);
        let row_of = move |index: Signal<usize>| {
            text(move || format!("line {}", index.get())).line_height(height)
        };
        let rows = move || measured_list(|| 3, 20.0, row_of).fill();
        let page = move || rows().content_insets(bars).stick_to_end();
        let mut app = Headless::new(200.0, VIEW, scale, move || page().position(position));
        app.settle();
        let (end, top) = (position.get(), top_of(&app, "line 2"));
        position.set(-10_000.0);
        app.settle();
        let is_there = position.get() == end && top_of(&app, "line 2") == top;
        assert!(is_there, "lines of {height} at {scale} pixels a point");
    }
}

#[test]
fn a_few_lines_go_with_the_bar_in_each_frame_whatever_else_is_there() {
    let bottom = signal(60.0);
    let badge = row().size(9.0, 9.0).absolute().top(0.0);
    let page = scroll().fill().children(lines(2)).child(badge);
    let page = page.content_insets(move || Insets::top(20.0) + Insets::bottom(bottom.get()));
    let mut app = open(|| page.stick_to_end());
    for step in 0..60 {
        let covered = 60.0 + (step % 20) as f32;
        bottom.set(covered);
        app.advance(1.0 / 120.0);
        assert_eq!(
            top_of(&app, "line 1") + LINE,
            VIEW - covered,
            "frame {step}"
        );
    }
}

#[test]
fn a_field_that_gets_the_keyboard_comes_out_from_under_a_bar() {
    for at_first in [-50.0, 230.0] {
        let is_typing = signal(false);
        let field = text_input(signal(String::new())).height(LINE);
        let field = field.placeholder("name").focused(is_typing);
        let page = scroll().fill().content_insets(BARS);
        let page = page.position(signal(at_first)).children(lines(6));
        let mut app = open(move || page.child(field).children(lines(9)));
        let is_between = |app: &Headless| {
            let words = top_of(app, "name") + LINE / 2.0;
            words - 10.0 >= HEADER && words + 10.0 <= VIEW - TABS
        };
        assert!(!is_between(&app), "it is under a bar");
        is_typing.set(true);
        app.settle();
        assert!(is_between(&app), "from {at_first}");
    }
}

#[test]
fn a_screen_reader_goes_from_zero_to_the_end() {
    let position = signal(0.0);
    let page = scroll().fill().content_insets(BARS).position(position);
    let app = open(|| page.children(lines(20)));
    let scroll_of = || {
        let read = access::elements().into_iter();
        let mut scrolls = read.filter_map(|read| read.scroll);
        scrolls
            .next()
            .map(|scroll| (scroll.scrolled, scroll.extent))
    };
    let whole = f64::from(20.0 * LINE + HEADER + TABS - VIEW);
    assert_eq!(scroll_of(), Some((0.0, whole)));
    drop(app);
}

#[test]
fn a_screen_reader_turns_pages_as_tall_as_what_is_between_the_bars() {
    let (position, pull) = (signal(0.0), signal(0.0));
    let told = Rc::new(Cell::new(0));
    let times = Rc::clone(&told);
    effect(move || {
        pull.get();
        times.set(times.get() + 1);
    });
    let page = scroll().fill().content_insets(BARS).position(position);
    let mut app = open(|| page.pull(pull).children(lines(20)));
    let mut turn = |action| {
        let mut read = access::elements().into_iter();
        let list = read.find(|read| read.scroll.is_some());
        access::perform(list.expect("the list").id, action);
        app.settle();
        (position.get(), told.replace(0) > 0)
    };
    let page = f64::from(0.85 * (VIEW - HEADER - TABS));
    turn(AccessAction::ScrollForward);
    assert_eq!(
        turn(AccessAction::ScrollForward),
        (2.0 * page - 50.0, false)
    );
    turn(AccessAction::ScrollBackward);
    position.set(-20.0);
    assert_eq!(turn(AccessAction::ScrollBackward), (-50.0, false));
    assert_eq!(turn(AccessAction::ScrollBackward), (-50.0, true), "a pull");
}

#[test]
fn pages_stop_where_the_content_rests() {
    let position = signal(0.0);
    let pages = (0..4).map(|_| row().width(200.0).shrink(0.0));
    let sides = Insets::horizontal(20.0);
    let strip = horizontal_scroll().paged().fill().content_insets(sides);
    let strip = strip.position(position).children(pages);
    let mut app = open(|| column().fill().child(strip));
    app.drag([180.0, 100.0], [60.0, 100.0], 0.1);
    app.settle();
    assert_eq!(position.get(), 180.0);
}

#[test]
fn the_thumb_goes_from_bar_to_bar() {
    let ends_of = |page: Element, along: usize| {
        let position = signal(0.0);
        let page = page.scroll_indicator(crate::Rgba::BLACK).position(position);
        let mut app = open(|| page);
        [-1e6, 1e6].map(|to| {
            position.set(to);
            app.settle();
            let scene = app.scene();
            let thumb = &scene[*scene.order().last().expect("the thumb's layer")];
            let Rect { w, h, .. } = thumb.quads.rects()[0];
            let start = thumb.offset()[along];
            [start, start + [w, h][along]]
        })
    };
    let page = scroll().fill().content_insets(BARS).children(lines(20));
    let [first, last] = ends_of(page, 1);
    assert_eq!([first[0], last[1]], [HEADER + 2.0, VIEW - TABS - 2.0]);

    let sides = Insets {
        left: 20.0,
        right: 30.0,
        ..Insets::default()
    };
    let wide = row().size(900.0, 50.0).shrink(0.0);
    let strip = horizontal_scroll().fill().content_insets(sides).child(wide);
    let [first, last] = ends_of(strip, 0);
    assert_eq!([first[0], last[1]], [22.0, 168.0]);
}

#[test]
fn what_scrolls_takes_the_insets_of_what_is_around_it() {
    let (is_loading, bars, position) = (signal(true), signal(BARS), signal(0.0));
    let mut app = open(|| {
        let shelf = || {
            horizontal_scroll()
                .shrink(0.0)
                .child(row().size(400.0, LINE))
        };
        let inner = || scroll().height(LINE).shrink(0.0).child(text("last"));
        let rows = move || {
            let lines = scroll().position(position).children(lines(9));
            lines.child(shelf()).child(inner())
        };
        let content = move |is_loading| if is_loading { text("Wait") } else { rows() };
        let content = one_of(is_loading, content).flex(1.0);
        column().fill().child(content).content_insets_within(bars)
    });
    is_loading.set(false);
    app.settle();
    assert_eq!(top_of(&app, "line 0"), HEADER);
    let mut top_at_the_end = || {
        position.set(10_000.0);
        app.settle();
        top_of(&app, "last")
    };
    assert_eq!(
        top_at_the_end(),
        VIEW - TABS - LINE,
        "at the top of its own"
    );
    bars.set(Insets::bottom(100.0));
    assert_eq!(top_at_the_end(), VIEW - 100.0 - LINE);
}

#[test]
fn what_has_insets_of_its_own_keeps_them() {
    let app = open(|| {
        let own = scroll().content_insets(Insets::top(10.0));
        let content = own.children(lines(20));
        column().fill().child(content).content_insets_within(BARS)
    });
    assert_eq!(top_of(&app, "line 0"), 10.0);
}
