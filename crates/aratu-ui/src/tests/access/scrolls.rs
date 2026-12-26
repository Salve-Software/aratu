use aratu_scene::Scene;
use aratu_shell::{AccessAction, AccessScroll, Role};

use super::{find, named, read};
use crate::host::{access, flush, testing};
use crate::{Headless, Insets, column, horizontal_scroll, list, mount, row, scroll, signal, text};

#[test]
fn content_scrolled_out_of_its_scroll_element_is_left_out() {
    let mut scene = Scene::new();
    let position = signal(0.0);
    let rows = (0..20).map(|index| text(format!("Row {index}")).height(40.0));
    let root = column()
        .fill()
        .child(scroll().height(100.0).position(position).children(rows));
    mount(&mut scene, root, 300.0, 400.0, 1.0);
    let before = read(&mut scene);

    position.set(400.0);
    let after = read(&mut scene);

    assert_eq!(
        before.len(),
        3,
        "rows 0 to 2 show in 100 points: {before:?}"
    );
    assert_eq!(after.first(), Some(&named(Role::Text, "Row 10")));
    assert_eq!(find("Row 10").frame[1], 0.0, "moved up by the scroll");
}

#[test]
fn what_scrolls_is_told_with_the_ways_it_can_go_and_turned_by_a_page() {
    let mut scene = Scene::new();
    let (down, across) = (signal(0.0), signal(0.0));
    let cards = (0..10).map(|at| text(format!("Card {at}")).size(100.0, 40.0).shrink(0.0));
    let shelf = horizontal_scroll().position(across).children(cards);
    let rows = (0..20).map(|at| text(format!("Row {at}")).height(40.0).shrink(0.0));
    let page = scroll()
        .height(200.0)
        .position(down)
        .child(shelf.shrink(0.0));
    let still = scroll().height(50.0).child(text("Still"));
    let root = column().fill().child(page.children(rows)).child(still);
    mount(&mut scene, root, 300.0, 400.0, 1.0);

    let ways = || {
        let read = access::elements().into_iter();
        let scrolls = read.filter_map(|one| Some((one.id, one.scroller, one.scroll?)));
        scrolls.collect::<Vec<_>>()
    };
    let goes = |(_, inside, scroll): &(u64, Option<usize>, AccessScroll)| {
        (*inside, scroll.can_scroll(false), scroll.can_scroll(true))
    };
    let axes: Vec<_> = ways()
        .iter()
        .map(|(.., scroll)| scroll.horizontal)
        .collect();
    assert_eq!(axes, [false, true], "a page goes down and a shelf across");
    let before = ways();
    let [(outer, ..), (inner, ..)] = before[..] else {
        panic!("a page and a shelf, not {before:?}");
    };
    let before: Vec<_> = before.iter().map(goes).collect();
    assert_eq!(before, [(None, false, true), (Some(0), false, true)]);
    assert_eq!(find("Row 1").scroller, Some(0));
    assert_eq!(find("Card 1").scroller, Some(1));
    assert_eq!(find("Still").scroller, None, "it has nowhere to go");

    access::perform(inner, AccessAction::ScrollForward);
    flush::flush(&mut scene, 300.0, 400.0, 1.0);
    assert_eq!((down.get(), across.get()), (0.0, 255.0));
    access::perform(outer, AccessAction::ScrollForward);
    flush::flush(&mut scene, 300.0, 400.0, 1.0);
    assert_eq!(down.get(), 170.0, "most of 200 points");
    let now = |ways: Vec<_>| ways.iter().map(goes).collect::<Vec<_>>();
    let shelf_gone = "the shelf is out of sight";
    assert_eq!(now(ways()), [(None, true, true)], "{shelf_gone}");
    for _ in 0..9 {
        access::perform(outer, AccessAction::ScrollForward);
        flush::flush(&mut scene, 300.0, 400.0, 1.0);
    }
    assert_eq!(now(ways()), [(None, true, false)]);
    access::perform(outer, AccessAction::ScrollBackward);
    flush::flush(&mut scene, 300.0, 400.0, 1.0);
    assert_eq!(down.get(), 640.0 - 170.0);
    access::perform(inner + (1 << 32), AccessAction::ScrollForward);
}

#[test]
fn what_scrolls_in_next_is_read_ahead_where_the_reader_needs_it() {
    let rows = |count: usize| {
        let row = |at: usize| {
            row()
                .height(50.0)
                .shrink(0.0)
                .child(text(format!("Row {at}")))
        };
        let rows = (0..count).map(row).collect::<Vec<_>>();
        scroll().size(300.0, 200.0).shrink(0.0).children(rows)
    };
    let mut scene = Scene::new();
    let page = column().fill().child(rows(20)).child(text("After"));
    mount(&mut scene, page, 300.0, 400.0, 1.0);
    let read = || -> Vec<(String, f32)> {
        let read = access::elements().into_iter();
        let read = read.filter(|element| element.scroll.is_none());
        read.map(|element| (element.label, element.frame[1]))
            .collect()
    };
    assert_eq!(read().len(), 5, "four rows in sight, and what comes after");
    testing::set_reads_ahead(true);
    let ahead = read();
    assert_eq!(ahead.len(), 9);
    assert_eq!(ahead[4], ("Row 4".into(), 200.0), "right below the edge");
    assert_eq!(ahead[8].0, "After", "in the order of the page");
}

#[test]
fn an_assistive_technology_scrolls_to_a_place() {
    for bar in [0.0, 50.0] {
        let position = signal(0.0);
        let mut scene = Scene::new();
        let tall = row().height(1_000.0).shrink(0.0);
        let bars = Insets {
            top: bar,
            ..Insets::default()
        };
        let page = scroll().fill().content_insets(bars).position(position);
        mount(&mut scene, page.child(tall), 300.0, 400.0, 1.0);
        let told = || access::elements()[0].scroll.expect("it scrolls").scrolled;
        let page = access::elements()[0].id;
        assert_eq!(told(), 0.0);
        let end = 600.0 + f64::from(bar);
        for (to, reached) in [(120.0, 120.0), (9_999.0, end), (-5.0, 0.0)] {
            access::perform(page, AccessAction::ScrollTo(to));
            flush::flush(&mut scene, 300.0, 400.0, 1.0);
            let shown = reached - f64::from(bar);
            assert_eq!((told(), position.get()), (reached, shown));
        }
    }
}

#[test]
fn an_element_half_out_of_sight_is_scrolled_until_it_is_whole() {
    let mut scene = Scene::new();
    let (down, across) = (signal(0.0), signal(0.0));
    let cards = (0..10).map(|at| text(format!("Card {at}")).size(80.0, 40.0).shrink(0.0));
    let shelf = horizontal_scroll().position(across).children(cards);
    let rows = (0..20).map(|at| text(format!("Row {at}")).height(40.0).shrink(0.0));
    let page = scroll().height(220.0).position(down).children(rows);
    let root = column().fill().child(page.child(shelf.shrink(0.0)));
    mount(&mut scene, root, 300.0, 400.0, 1.0);
    let mut reveal = |label: &str| {
        access::perform(find(label).id, AccessAction::Reveal);
        flush::flush(&mut scene, 300.0, 400.0, 1.0);
        find(label).frame
    };

    let [_, y, _, height] = reveal("Row 5");
    assert_eq!((height, y), (40.0, 220.0 - 40.0 - 8.0), "a little above it");
    let before = down.get();
    reveal("Row 4");
    assert_eq!(down.get(), before, "it was whole already");
    down.set(10_000.0);
    flush::flush(&mut scene, 300.0, 400.0, 1.0);
    let mut reveal = |label: &str| {
        access::perform(find(label).id, AccessAction::Reveal);
        flush::flush(&mut scene, 300.0, 400.0, 1.0);
        find(label).frame
    };
    let [x, _, width, _] = reveal("Card 3");
    assert_eq!((x, width), (220.0, 80.0), "brought along the shelf");
    assert_eq!(across.get(), 20.0);

    let gone = find("Card 0").id + (1 << 32);
    access::perform(gone, AccessAction::Reveal);
    flush::flush(&mut scene, 300.0, 400.0, 1.0);
    assert_eq!(across.get(), 20.0, "the element of this id is gone");
}

#[test]
fn a_page_turned_while_a_list_coasts_stops_it_there() {
    let mut scene = Scene::new();
    let position = signal(0.0);
    let rows = list(500, 40.0, |index| {
        text(move || format!("Row {}", index.get()))
    });
    let root = column().fill().child(rows.fill().position(position));
    mount(&mut scene, root, 300.0, 400.0, 1.0);
    let flush = |scene: &mut Scene| flush::flush(scene, 300.0, 400.0, 1.0);
    flush(&mut scene);
    let page = access::elements()[0].id;

    testing::drag_begin(&scene, 150.0, 300.0, 0.0);
    for step in 1..=5 {
        let at = 0.01 * f64::from(step);
        testing::drag_move(150.0, 300.0 - 40.0 * step as f32, at);
        flush(&mut scene);
    }
    assert!(testing::drag_end(0.05), "it coasts");
    let let_go = position.get();
    testing::coast(1.0 / 60.0);
    flush(&mut scene);
    let coasted = position.get();
    assert!(coasted > let_go);
    access::perform(page, AccessAction::ScrollForward);
    flush(&mut scene);
    let turned = position.get();
    assert!((turned - coasted - 340.0).abs() < 0.01);
    testing::coast(1.0 / 60.0);
    flush(&mut scene);
    assert_eq!(position.get(), turned, "where the page was turned to");
}

#[test]
fn rows_of_a_list_are_read_in_order_whichever_was_mounted_first() {
    let mut scene = Scene::new();
    let position = signal(0.0);
    let rows = list(100, 40.0, |index| {
        text(move || format!("Row {}", index.get()))
    });
    let root = column().fill().child(rows.height(200.0).position(position));
    mount(&mut scene, root, 300.0, 400.0, 1.0);

    for scrolled in [0.0, 130.0, 2_000.0, 1_850.0, 90.0] {
        position.set(scrolled);
        let first = (scrolled / 40.0) as usize;
        let last = ((scrolled + 200.0) / 40.0).ceil() as usize;
        let expected: Vec<_> = (first..last)
            .map(|at| named(Role::Text, &format!("Row {at}")))
            .collect();
        assert_eq!(read(&mut scene), expected, "at {scrolled}");
    }
}

#[test]
fn what_scrolls_is_read_where_it_is_among_the_rest() {
    let mut scene = Scene::new();
    let rows = list(100, 40.0, |index| {
        text(move || format!("Row {}", index.get()))
    });
    let root = column()
        .fill()
        .child(text("Inbox").height(20.0).shrink(0.0))
        .child(rows.height(80.0))
        .child(text("Below").height(20.0).shrink(0.0));
    mount(&mut scene, root, 300.0, 400.0, 1.0);
    flush::flush(&mut scene, 300.0, 400.0, 1.0);

    let read = access::elements();
    let labels: Vec<_> = read.iter().map(|one| one.label.as_str()).collect();
    assert_eq!(labels, ["Inbox", "", "Row 0", "Row 1", "Below"]);
    let inside: Vec<_> = read.iter().map(|one| one.scroller).collect();
    assert_eq!(inside, [None, None, Some(1), Some(1), None]);
}

#[test]
fn a_list_says_how_many_it_has_and_where_each_row_is() {
    let mut scene = Scene::new();
    let rows = list(500, 30.0, |index| {
        row().child(text(move || format!("Row {}", index.get())).font_size(12.0))
    });
    mount(
        &mut scene,
        column().fill().child(rows.fill()),
        300.0,
        400.0,
        1.0,
    );
    let read = access::elements();
    let scroll = read
        .iter()
        .find_map(|access| access.scroll)
        .expect("the list");
    assert_eq!(scroll.rows, Some(500));
    assert_eq!(find("Row 0").index, Some(0));
    assert_eq!(find("Row 7").index, Some(7));
}

#[test]
fn what_a_scroll_view_cuts_is_not_read() {
    let line = |name: &str| text(name).height(100.0).shrink(0.0);
    let flag = row().absolute().top(-90.0).size(40.0, 40.0).on_tap(|| ());
    let flagged = column()
        .child(line("Third"))
        .child(flag.accessibility_label("Flag"));
    let page = scroll()
        .height(150.0)
        .child(line("First"))
        .child(line("Second"))
        .child(flagged);
    let app = Headless::new(300.0, 400.0, 1.0, || column().fill().child(page));
    assert_eq!(app.read(), ["First", "Second", "Flag"]);
}
