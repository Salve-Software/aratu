use aratu_scene::{QuadStyle, Rect, Rgba, Scene};
use aratu_shell::{AccessAction, EditState, Key, Modifiers, Role};

use crate::host::handles::HandleStyle;
use crate::host::wishes::take_requests;
use crate::host::wishes::wishes;
use crate::host::{access, flush, gestures, testing, text_input};
use crate::{
    Element, Icon, Signal, Span, column, hide_keyboard, mount, rich, signal, span, text, text_area,
};

const TEXT: &str = "The crabs climb the roots when the tide comes in, and come down to eat \
                    when it leaves the mud to the sun and to them.";
const TINT: Rgba = Rgba::rgb(0, 90, 200);
const CRAB: Icon = Icon::new("<svg viewBox='0 0 1 1'><path d='M0 0h1v1H0z'/></svg>");
const VIEW: (f32, f32) = (300.0, 400.0);
const COMMAND: Modifiers = Modifiers {
    shift: false,
    alt: false,
    command: true,
};
const SHIFT: Modifiers = Modifiers {
    shift: true,
    alt: false,
    command: false,
};

fn flush(scene: &mut Scene) {
    flush::flush(scene, VIEW.0, VIEW.1, 1.0);
}

fn open(root: Element, manner: HandleStyle) -> Scene {
    let mut scene = Scene::new();
    mount(&mut scene, root, VIEW.0, VIEW.1, 1.0);
    testing::set_handle_style(manner);
    flush(&mut scene);
    scene
}

fn page(child: Element) -> Element {
    column().fill().padding(20.0).child(child)
}

fn words() -> Element {
    text(TEXT)
        .font_size(16.0)
        .line_height(20.0)
        .selectable()
        .tint(TINT)
}

fn point(byte: usize) -> [f32; 2] {
    let caret = testing::caret_at(byte);
    [caret.x, caret.y + caret.h / 2.0]
}

fn word(of: &str) -> (usize, usize) {
    let start = TEXT.find(of).expect("a word of the text");
    (start, start + of.len())
}

fn selected() -> (usize, usize) {
    let state = text_input::text_input()
        .expect("the text has the focus")
        .state;
    (state.anchor, state.cursor)
}

fn tap(scene: &mut Scene, [x, y]: [f32; 2], now: f64) -> bool {
    testing::pointer_down(scene, x, y, true, now);
    let lifted = testing::pointer_up(scene, x, y, now + 0.1);
    flush(scene);
    lifted.focuses_field
}

fn stay(scene: &mut Scene, [x, y]: [f32; 2]) -> bool {
    testing::pointer_down(scene, x, y, true, 0.0);
    gestures::fire_long_presses(0.5);
    flush(scene);
    let lifted = testing::pointer_up(scene, x, y, 0.9);
    flush(scene);
    lifted.focuses_field
}

fn carets(scene: &Scene) -> Vec<Rect> {
    let layers = scene.order().iter().map(|layer| &scene[*layer]);
    let text = layers.filter(|layer| !layer.glyphs.is_empty());
    let quads = text.flat_map(|layer| layer.quads.rects().iter().zip(layer.quads.styles()));
    let tinted = quads.filter(|(rect, style)| rect.w > 0.0 && style.fill == TINT);
    tinted.map(|(rect, _)| *rect).collect()
}

#[test]
fn a_finger_that_stays_selects_a_word_and_brings_no_keyboard() {
    for manner in [HandleStyle::Drops, HandleStyle::Pins] {
        let mut scene = open(page(words()), manner);
        let (start, end) = word("crabs");
        assert!(
            !stay(&mut scene, point(start + 2)),
            "no keyboard for {manner:?}"
        );

        assert_eq!(selected(), (start, end), "{manner:?}");
        assert!(wishes().menu.is_some(), "copy, for {manner:?}");
        assert!(text_input::text_input().is_some_and(|input| input.read_only));
        hide_keyboard();
        assert_eq!(take_requests().keyboard, None);
        assert_eq!(testing::next_blink(), None, "nothing blinks");
    }
}

#[test]
fn a_selection_shows_on_a_card_that_stays_after_another_left() {
    let cards = signal(vec![1, 2]);
    let card = |_: &i32| {
        let inside = column().padding(4.0).background(Rgba::rgb(230, 230, 230));
        column()
            .background(Rgba::WHITE)
            .child(inside.child(words()))
    };
    let all = column().each_once(
        move || cards.get(),
        |card| *card as u32,
        move |id| card(&id),
    );
    let mut scene = open(page(all), HandleStyle::Drops);
    cards.set(vec![2]);
    flush(&mut scene);

    let at = point(6);
    stay(&mut scene, at);
    let layers = scene.order().iter().map(|layer| &scene[*layer]);
    let text = layers.filter(|layer| !layer.glyphs.is_empty());
    let mut quads = text.flat_map(|layer| layer.quads.rects().iter().zip(layer.quads.styles()));
    let is_there =
        |(rect, style): &(&Rect, &QuadStyle)| rect.contains(at[0], at[1]) && style.fill.0[3] > 0;
    let top = quads.rfind(is_there);
    let Rgba([red, green, blue, _]) = top.expect("a card").1.fill;
    assert_eq!(Rgba::rgb(red, green, blue), TINT);
}

#[test]
fn two_taps_select_a_word_and_another_takes_it_away() {
    let mut scene = open(page(words()), HandleStyle::Drops);
    let (start, end) = word("roots");
    assert!(!tap(&mut scene, point(start + 1), 0.0));
    assert_eq!(text_input::text_input(), None, "a tap selects nothing");
    assert!(!tap(&mut scene, point(start + 1), 0.2));
    assert_eq!(selected(), (start, end));
    assert!(wishes().menu.is_some());

    assert!(!tap(&mut scene, point(start + 1), 5.0));
    assert_eq!(text_input::text_input(), None);
    assert_eq!(wishes().menu, None);
}

#[test]
fn a_tap_on_it_goes_to_what_it_is_in() {
    let tapped = signal(0);
    let card = column()
        .child(words())
        .on_tap(move || tapped.set(tapped.get() + 1));
    let mut scene = open(page(card), HandleStyle::Drops);
    tap(&mut scene, point(6), 0.0);
    assert_eq!(tapped.get(), 1);
    assert_eq!(text_input::text_input(), None);
}

#[test]
fn a_mouse_drags_a_selection_and_no_caret_shows() {
    let mut scene = open(page(words()), HandleStyle::Drops);
    let [x, y] = point(4);
    assert!(
        !testing::pointer_down(&mut scene, x, y, false, 0.0),
        "no input method"
    );
    flush(&mut scene);
    assert_eq!(selected(), (4, 4));
    assert_eq!(carets(&scene), []);

    let [x, y] = point(15);
    testing::pointer_move(x, y, 0.1);
    testing::pointer_up(&scene, x, y, 0.2);
    flush(&mut scene);
    assert_eq!(selected(), (4, 15));
}

#[test]
fn keys_move_and_select_but_write_nothing() {
    let (value, submitted) = (signal(TEXT.to_owned()), signal(false));
    let area = text_area(value)
        .read_only()
        .font_size(16.0)
        .line_height(20.0)
        .tint(TINT)
        .on_submit(move |_| submitted.set(true));
    let mut scene = open(page(area), HandleStyle::Drops);
    let [x, y] = point(4);
    testing::pointer_down(&mut scene, x, y, false, 0.0);
    testing::pointer_up(&scene, x, y, 0.1);

    text_input::type_text("x");
    text_input::compose("á");
    for key in [Key::Backspace, Key::Delete, Key::Enter] {
        text_input::key(key, Modifiers::default());
    }
    text_input::key(Key::Enter, COMMAND);
    text_input::key(Key::Character('x'), COMMAND);
    access::perform(access::elements()[0].id, AccessAction::SetText("x".into()));
    flush(&mut scene);
    assert_eq!(value.get(), TEXT);
    assert!(!submitted.get());
    assert_eq!(selected(), (4, 4));
    assert_eq!(carets(&scene), []);

    text_input::key(Key::Right, SHIFT);
    assert_eq!(selected(), (4, 5));
    text_input::key(Key::Character('a'), COMMAND);
    assert_eq!(selected(), (0, TEXT.len()));
    text_input::key(Key::Escape, Modifiers::default());
    assert_eq!(text_input::text_input(), None);
}

#[test]
fn what_the_system_selects_is_taken_and_what_it_writes_is_not() {
    let mut scene = open(page(words()), HandleStyle::Drops);
    let (start, end) = word("tide");
    tap(&mut scene, point(start), 0.0);
    tap(&mut scene, point(start), 0.2);
    assert_eq!(selected(), (start, end));

    let state = |text: &str, cursor| EditState {
        text: text.to_owned(),
        anchor: 0,
        cursor,
        composing: None,
    };
    text_input::restore(state(TEXT, TEXT.len()));
    assert_eq!(selected(), (0, TEXT.len()), "all of it, as a menu selects");
    text_input::restore(state("cut", 0));
    flush(&mut scene);
    assert_eq!(selected(), (0, TEXT.len()));
    assert_eq!(
        text_input::text_input().map(|input| input.state.text),
        Some(TEXT.into())
    );
}

#[test]
fn readers_read_it_as_text_that_nothing_focuses() {
    let mut scene = open(page(words()), HandleStyle::Drops);
    let read = access::elements();
    assert_eq!(read.len(), 1);
    assert_eq!((read[0].role, read[0].label.as_str()), (Role::Text, TEXT));
    assert_eq!(read[0].field, None);
    access::perform(read[0].id, AccessAction::Activate);
    flush(&mut scene);
    assert_eq!(text_input::text_input(), None);
}

#[test]
fn it_shows_what_its_content_says() {
    let crabs = signal(1);
    let words = text(move || format!("{} crabs", crabs.get())).selectable();
    let mut scene = open(page(words), HandleStyle::Drops);
    assert_eq!(access::elements()[0].label, "1 crabs");
    crabs.set(2);
    flush(&mut scene);
    assert_eq!(access::elements()[0].label, "2 crabs");
}

#[test]
fn it_takes_the_room_the_text_would() {
    let plain = text(TEXT).font_size(16.0).line_height(20.0);
    let root = column().width(VIEW.0).child(plain).child(words());
    let _scene = open(root, HandleStyle::Drops);
    let read = access::elements();
    assert_eq!(read.len(), 2);
    assert_eq!(
        read[0].frame[2..],
        read[1].frame[2..],
        "as wide and as tall"
    );
    assert_eq!(read[1].frame[1], read[0].frame[1] + read[0].frame[3]);
}

#[test]
fn it_adds_no_layer_to_the_scene() {
    let page = |selectable: bool| {
        let paragraphs = (0..3).map(move |at| {
            let words = text(format!("{at} {TEXT}"));
            if selectable {
                words.selectable()
            } else {
                words
            }
        });
        crate::scroll().fill().children(paragraphs)
    };
    let layers = |root| open(root, HandleStyle::Drops).order().len();
    assert_eq!(layers(page(true)), layers(page(false)));
    let scrolls = text_area(signal(TEXT.to_owned())).read_only().max_lines(2);
    assert_eq!(layers(page(false).child(scrolls)), layers(page(false)) + 1);
}

fn terms(opened: Signal<u32>) -> Element {
    let open = move || opened.update(|opened| *opened += 1);
    let spans = [
        span("By going on you agree to ").bold(),
        span("the terms of the tide").on_tap(open),
        Span::from(CRAB),
        span("."),
    ];
    rich(spans)
        .font_size(16.0)
        .line_height(20.0)
        .selectable()
        .tint(TINT)
}

fn click(scene: &mut Scene, [x, y]: [f32; 2], now: f64) {
    testing::pointer_down(scene, x, y, false, now);
    testing::pointer_up(scene, x, y, now + 0.1);
    flush(scene);
}

#[test]
fn a_text_in_spans_is_selected_as_one_without_its_icons() {
    let glyphs = |scene: &Scene| -> usize {
        let layers = scene.layers().iter();
        layers.map(|layer| layer.glyphs.len()).sum()
    };
    let mut scene = open(page(terms(signal(0))), HandleStyle::Drops);
    let before = glyphs(&scene);
    click(&mut scene, point(4), 0.0);
    text_input::key(Key::Character('a'), COMMAND);
    flush(&mut scene);

    let copied = testing::copied().expect("something is selected");
    assert_eq!(copied, "By going on you agree to the terms of the tide.");
    assert_eq!(glyphs(&scene), before, "it looks as it did");
}

#[test]
fn a_click_on_a_link_opens_it_and_a_drag_over_it_selects() {
    let opened = signal(0);
    let mut scene = open(page(terms(opened)), HandleStyle::Drops);
    let link = "By going on you agree to ".len();
    click(&mut scene, point(link + 3), 0.0);
    assert_eq!(opened.get(), 1);
    tap(&mut scene, point(link + 3), 2.0);
    assert_eq!(opened.get(), 2);

    let [x, y] = point(link + 1);
    testing::pointer_down(&mut scene, x, y, false, 4.0);
    let [x, y] = point(link + 9);
    testing::pointer_move(x, y, 4.1);
    testing::pointer_up(&scene, x, y, 4.2);
    flush(&mut scene);
    assert_eq!(opened.get(), 2, "it was let go over the same link");
    assert_eq!(testing::copied().as_deref(), Some("he terms"));
}

#[test]
fn a_reader_finds_the_links_of_a_text_that_can_be_selected() {
    let opened = signal(0);
    let _scene = open(page(terms(opened)), HandleStyle::Drops);
    let elements = access::elements();
    let read: Vec<(&str, Role)> = elements
        .iter()
        .map(|element| (element.label.as_str(), element.role))
        .collect();
    let words = "By going on you agree to the terms of the tide.";
    let link = "the terms of the tide";
    assert_eq!(read, [(words, Role::Text), (link, Role::Button)]);
    access::perform(elements[1].id, AccessAction::Activate);
    assert_eq!(opened.get(), 1);
}

#[test]
fn spans_that_change_are_selected_as_they_are_then() {
    let count = signal(2);
    let words = rich(move || vec![span(count.get().to_string()).bold(), span(" crabs")]);
    let mut scene = open(page(words.selectable()), HandleStyle::Drops);
    count.set(12);
    flush(&mut scene);
    click(&mut scene, point(4), 0.0);
    text_input::key(Key::Character('a'), COMMAND);
    assert_eq!(testing::copied().as_deref(), Some("12 crabs"));
}

#[test]
fn a_mouse_that_selects_does_not_tap_what_the_text_is_in() {
    let tapped = signal(0);
    let card = column()
        .child(words())
        .on_tap(move || tapped.set(tapped.get() + 1));
    let mut scene = open(page(card), HandleStyle::Drops);
    let [x, y] = point(4);
    testing::pointer_down(&mut scene, x, y, false, 0.0);
    let [x, y] = point(15);
    testing::pointer_move(x, y, 0.1);
    testing::pointer_up(&scene, x, y, 0.2);
    assert_eq!(tapped.get(), 0);
    click(&mut scene, point(6), 2.0);
    assert_eq!(tapped.get(), 1);
}
