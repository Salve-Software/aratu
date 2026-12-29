use aratu_scene::{Rect, Rgba, Scene};
use aratu_shell::{AccessAction, Role};

use crate::host::{access, environment};
use crate::{Align, Element, Headless, Icon, Node, Signal, column, rich, row, signal, span, text};

const RED: Rgba = Rgba::rgb(255, 0, 0);
const BLUE: Rgba = Rgba::rgb(0, 0, 255);

fn letters(scene: &Scene) -> Vec<(Rect, Rgba)> {
    let layers = scene.layers().iter();
    let glyphs = layers.flat_map(|layer| layer.glyphs.rects().iter().zip(layer.glyphs.styles()));
    let shown = glyphs.filter(|(rect, _)| rect.w > 0.0);
    let mut letters: Vec<_> = shown.map(|(rect, style)| (*rect, style.color)).collect();
    letters.sort_by(|(one, _), (other, _)| one.x.total_cmp(&other.x));
    letters
}

fn app(width: f32, root: impl FnOnce() -> Element) -> Headless {
    Headless::new(width, 200.0, 1.0, move || column().fill().child(root()))
}

fn terms(row_taps: Signal<u32>, link_taps: Signal<u32>) -> Element {
    row()
        .on_tap(move || row_taps.update(|taps| *taps += 1))
        .child(
            rich([
                span("By going on you agree to "),
                span("the terms")
                    .color(BLUE)
                    .underline()
                    .on_tap(move || link_taps.update(|taps| *taps += 1)),
                span(" of the harbor."),
            ])
            .shrink(1.0),
        )
}

#[test]
fn a_link_is_tapped_and_what_is_around_it_is_not() {
    let (row_taps, link_taps) = (signal(0), signal(0));
    let mut app = app(400.0, move || {
        rich([
            span("Read "),
            span("the terms").on_tap(move || link_taps.update(|taps| *taps += 1)),
            span(" of the harbor."),
        ])
        .on_tap(move || row_taps.update(|taps| *taps += 1))
    });
    let words = app.find("Read").expect("the text");
    assert_eq!(words.label, "Read the terms of the harbor.");
    let link = letters(app.scene())[4..12].to_vec();
    let on = |letter: usize| [link[letter].0.x + 2.0, 10.0];
    let [x, y] = on(3);
    app.tap_at(x, y);
    assert_eq!((row_taps.get(), link_taps.get()), (0, 1));
    app.tap_at(3.0, 10.0);
    assert_eq!((row_taps.get(), link_taps.get()), (1, 1));
    app.tap_at(390.0, 10.0);
    assert_eq!((row_taps.get(), link_taps.get()), (2, 1), "past the words");
}

#[test]
fn a_link_in_a_row_that_is_tapped_is_still_a_link() {
    let (row_taps, link_taps) = (signal(0), signal(0));
    let mut app = app(130.0, move || terms(row_taps, link_taps));
    let blue: Vec<Rect> = letters(app.scene())
        .into_iter()
        .filter_map(|(rect, color)| (color == BLUE).then_some(rect))
        .collect();
    let rows = blue.iter().map(|rect| (rect.y / 20.0) as u32);
    assert!(
        rows.clone().max() > rows.min(),
        "it goes on in another row: {blue:?}"
    );
    for rect in [blue[0], blue[blue.len() - 1]] {
        app.tap_at(rect.x + rect.w / 2.0, rect.y);
    }
    assert_eq!((row_taps.get(), link_taps.get()), (0, 2));
    app.tap_at(4.0, 6.0);
    assert_eq!((row_taps.get(), link_taps.get()), (1, 2));
}

#[test]
fn a_finger_that_goes_away_from_a_link_does_not_tap_it() {
    let taps = signal(0);
    let mut app = app(400.0, move || {
        rich([
            span("terms").on_tap(move || taps.update(|taps| *taps += 1)),
            span(" and more"),
        ])
    });
    app.drag([10.0, 10.0], [90.0, 10.0], 0.1);
    assert_eq!(taps.get(), 0);
}

#[test]
fn a_reader_finds_a_link_in_its_text_and_activates_it() {
    let taps = signal(0);
    let mut app = app(400.0, move || {
        rich([
            span("See "),
            span("the chart").on_tap(move || taps.update(|taps| *taps += 1)),
            span(" and "),
            span("the list").on_tap(move || taps.update(|taps| *taps += 10)),
        ])
    });
    assert_eq!(
        app.read(),
        ["See the chart and the list", "the chart", "the list"]
    );
    let elements = app.elements();
    let links = elements[1..].iter().map(|link| (link.role, link.role_name));
    assert!(links.eq([(Role::Link, "Link"); 2]));
    let ids: Vec<u64> = elements.iter().map(|element| element.id).collect();
    assert!(ids[0] != ids[1] && ids[1] != ids[2]);
    let [[x, .., width, _], [next, ..]] = [elements[1].frame, elements[2].frame];
    assert!(x > 10.0 && x + width < next);
    access::perform(ids[2], AccessAction::Activate);
    assert_eq!(taps.get(), 10);
    app.tap("the chart");
    assert_eq!(taps.get(), 11);
}

#[test]
fn parts_that_read_a_signal_change_with_it_and_a_link_may_change_its_own() {
    let count = signal(0);
    let mut app = app(400.0, move || {
        rich(move || {
            let mut spans = vec![span(format!("{} liked by ", count.get()))];
            if count.get() < 3 {
                spans.push(
                    span("you")
                        .bold()
                        .on_tap(move || count.update(|count| *count += 1)),
                );
            }
            spans
        })
    });
    for taps in 0..3 {
        assert_eq!(app.read()[0], format!("{taps} liked by you"));
        app.tap("you");
    }
    assert_eq!(app.read(), ["3 liked by "]);
}

#[test]
fn only_what_has_no_color_of_its_own_takes_that_of_the_text() {
    const SQUARE: Icon = Icon::new("<svg viewBox='0 0 1 1'><path d='M0 0h1v1H0z'/></svg>");
    let ink = signal(Rgba::BLACK);
    let mut app = app(400.0, move || {
        rich([span("ab").color(RED), span("cd"), SQUARE.into()]).color(move || ink.get())
    });
    let colors = |app: &Headless| -> Vec<Rgba> {
        letters(app.scene())
            .into_iter()
            .map(|(_, color)| color)
            .collect()
    };
    assert_eq!(
        colors(&app),
        [RED, RED, Rgba::BLACK, Rgba::BLACK, Rgba::BLACK]
    );
    ink.set(BLUE);
    app.advance(0.01);
    assert_eq!(colors(&app), [RED, RED, BLUE, BLUE, BLUE]);
    assert_eq!(app.read(), ["abcd"], "an icon has no name");

    let before = letters(app.scene())[4].0.w;
    environment::set_text_scale(1.5);
    app.advance(0.01);
    let after = letters(app.scene())[4].0.w;
    environment::set_text_scale(1.0);
    assert_eq!((before, after), (16.0, 24.0));
}

#[test]
fn a_text_written_in_the_place_of_one_with_a_link_has_none() {
    let taps = signal(0);
    let link = move || span("the shore").on_tap(move || taps.update(|taps| *taps += 1));
    let words = Node::new(rich([span("Go to "), link()]));
    let mut app = app(400.0, move || column().node(words));
    assert_eq!(app.read(), ["Go to the shore", "the shore"]);
    words.set_text("Go home");
    app.settle();
    assert_eq!(app.read(), ["Go home"]);
    app.tap_at(50.0, 10.0);
    assert_eq!(taps.get(), 0);
}

#[test]
fn a_span_keeps_its_color_where_it_comes_after_that_of_the_text() {
    let ink = signal(BLUE);
    let mut app = app(400.0, move || {
        rich(|| vec![span("ab").color(RED), span("cd")]).color(move || ink.get())
    });
    let colors = |app: &Headless| {
        let letters = letters(app.scene()).into_iter();
        letters.map(|(_, color)| color).collect::<Vec<_>>()
    };
    assert_eq!(colors(&app), [RED, RED, BLUE, BLUE]);
    ink.set(Rgba::BLACK);
    app.advance(0.01);
    assert_eq!(colors(&app), [RED, RED, Rgba::BLACK, Rgba::BLACK]);
}

#[test]
fn a_span_follows_the_colors_that_it_is_told() {
    let (ink, ground) = (signal(BLUE), signal(RED));
    let parts = move || {
        let word = span("cd").color(move || ink.get()).background(ground);
        vec![span("ab").color(ink), word, span("ef").color(BLUE)]
    };
    for is_told_anew in [false, true] {
        let mut app = app(400.0, move || {
            if is_told_anew {
                rich(parts)
            } else {
                rich(parts())
            }
        });
        let inks = |app: &Headless| {
            letters(app.scene())
                .iter()
                .map(|(_, ink)| *ink)
                .collect::<Vec<_>>()
        };
        assert_eq!(inks(&app), [BLUE; 6]);
        let behind = grounds(app.scene());
        assert_eq!(behind.len(), 1);
        ink.set(RED);
        ground.set(BLUE);
        app.advance(0.01);
        assert_eq!(inks(&app), [RED, RED, RED, RED, BLUE, BLUE]);
        assert_eq!(grounds(app.scene()), []);
        ink.set(BLUE);
        ground.set(RED);
        app.advance(0.01);
        assert_eq!(inks(&app), [BLUE; 6]);
        assert_eq!(grounds(app.scene()), behind);
    }
}

fn grounds(scene: &Scene) -> Vec<Rect> {
    let layers = scene.layers().iter();
    let quads = layers.flat_map(|layer| layer.quads.rects().iter().zip(layer.quads.styles()));
    let shown = quads.filter(|(rect, style)| rect.w > 0.0 && style.fill == RED);
    shown.map(|(rect, _)| *rect).collect()
}

#[test]
fn a_color_behind_a_word_is_where_its_letters_are() {
    let (word, is_found) = (signal("the".to_owned()), signal(true));
    let mut app = app(400.0, move || {
        rich(move || {
            let word = span(word.get());
            let word = if is_found.get() {
                word.background(RED)
            } else {
                word
            };
            vec![span("Read "), word, span(" terms")]
        })
    });
    let past_the_letters = |app: &Headless, count: usize| {
        let letters = letters(app.scene());
        let (first, last) = (letters[4].0, letters[3 + count].0);
        let [ground] = grounds(app.scene())[..] else {
            panic!("one ground");
        };
        let sides = [first.x - ground.x, ground.x + ground.w - last.x - last.w];
        sides.map(|side| (0.5..5.0).contains(&side))
    };
    assert_eq!(past_the_letters(&app, 3), [true; 2]);
    word.set("all of the".to_owned());
    app.advance(0.01);
    assert_eq!(past_the_letters(&app, 8), [true; 2]);
    is_found.set(false);
    app.advance(0.01);
    assert_eq!(grounds(app.scene()), []);
}

#[test]
fn a_rich_text_that_becomes_a_plain_one_before_it_is_drawn_has_no_links() {
    let around = Node::new(column());
    let mut app = app(400.0, move || column().node(around));
    let words = Node::new(rich([span("Go to "), span("the shore").on_tap(|| ())]));
    around.append(words);
    assert!(words.frame().is_some(), "it is measured");
    words.describe(text("Go"));
    app.settle();
    assert_eq!(app.read(), ["Go"]);
}

#[test]
fn a_rich_text_is_as_large_before_it_is_drawn_as_then() {
    let around = Node::new(column().align(Align::Start));
    let mut app = app(400.0, move || column().node(around));
    let words = Node::new(rich([span("Go to "), span("the shore").on_tap(|| ())]));
    around.append(words);
    let told = words.frame().expect("it is there");
    app.settle();
    assert_eq!(Some(told), words.frame());
    assert!((50.0..300.0).contains(&told.w), "{told:?}");
    assert_eq!(app.read(), ["Go to the shore", "the shore"]);
}

#[test]
fn what_is_written_over_a_rich_text_before_it_is_drawn_stays() {
    let words = Node::new(rich([span("Go to "), span("the shore").on_tap(|| ())]));
    words.set_text("Go home");
    let mut app = app(400.0, move || column().node(words));
    app.settle();
    assert_eq!(app.read(), ["Go home"]);
}

#[test]
fn a_link_with_no_room_to_show_is_not_read() {
    let width = signal(200.0);
    let mut app = app(400.0, move || {
        let link = rich([span("Go to "), span("the shore").on_tap(|| ())]);
        column().width(width).child(link.padding(10.0).height(40.0))
    });
    assert_eq!(app.read(), ["Go to the shore", "the shore"]);
    width.set(20.0);
    app.settle();
    assert!(!app.read().contains(&"the shore".to_owned()));
}
