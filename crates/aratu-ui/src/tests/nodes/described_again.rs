//! An element that is described again keeps its place and what goes on in it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use aratu_image::encode_png;
use aratu_scene::{Image, Layer, QuadKind};

use super::super::{BLUE, GREEN, RED, quad_at};
use super::{card, screen};
use crate::host::wishes::take_requests;
use crate::host::{native_views, testing};
use crate::{
    Element, Headless, ImageSource, Insets, Material, NativeView, Node, Shadow, Signal, Spring,
    animate, canvas, column, image, list, memo, native, on_cleanup, row, scroll, show, signal,
    text, text_input,
};

fn fill(app: &Headless, y: f32) -> crate::Rgba {
    quad_at(app.scene(), 50.0, y).1.fill
}

fn top(node: Node) -> f32 {
    node.frame().expect("it is there").y
}

#[test]
fn it_keeps_its_children_and_how_far_it_scrolled() {
    let (mut app, all) = screen();
    let rows = Node::new(scroll().height(100.0).background(GREEN));
    let lines: Vec<_> = (0..20).map(|_| card(20.0)).collect();
    for line in &lines {
        rows.append(*line);
    }
    all.append(rows);
    all.append(card(10.0));
    app.settle();
    app.drag([50.0, 90.0], [50.0, 40.0], 0.5);
    app.settle();
    let scrolled = top(lines[0]);
    assert!(scrolled < -30.0);
    rows.describe(scroll().height(200.0).padding(5.0).background(BLUE));
    assert_eq!(top(lines[0]), scrolled + 5.0);
    app.settle();
    assert_eq!(top(lines[0]), scrolled + 5.0);
    let edge = quad_at(app.scene(), 2.0, 150.0);
    assert_eq!((edge.0.h, edge.1.fill), (200.0, BLUE));
    rows.describe(column());
    app.settle();
    assert_eq!([lines[0], lines[1]].map(top), [0.0, 20.0]);
    rows.describe(scroll().height(100.0));
    app.settle();
    assert_eq!(top(lines[0]), 0.0);
    assert!(app.scene().hit_test(50.0, 115.0).is_none());
}

#[test]
fn it_shows_its_start_and_stays_there_once_it_only_clips() {
    for bars in [0.0, 9.0] {
        let (mut app, all) = screen();
        let bars = Insets {
            top: bars,
            ..Insets::default()
        };
        let rows = Node::new(scroll().height(100.0).content_insets(bars));
        let line = card(300.0);
        rows.append(line);
        all.append(rows);
        app.settle();
        app.drag([50.0, 90.0], [50.0, 40.0], 0.5);
        app.settle();
        assert!(top(line) < -30.0);
        rows.describe(column().height(100.0).clip());
        assert_eq!(top(line), 0.0);
        app.settle();
        app.drag([50.0, 90.0], [50.0, 40.0], 0.5);
        app.settle();
        assert_eq!(top(line), 0.0);
    }
}

#[test]
fn it_knows_at_once_how_far_new_bars_let_it_go() {
    let (mut app, all) = screen();
    let (rows, line) = (Node::new(scroll().height(100.0)), card(300.0));
    rows.append(line);
    all.append(rows);
    app.settle();
    app.drag([50.0, 90.0], [50.0, -400.0], 0.5);
    app.settle();
    assert_eq!(top(line), -200.0, "at its end");
    let bars = Insets {
        top: 10.0,
        bottom: 30.0,
        ..Insets::default()
    };
    for (height, at) in [(200.0, -130.0), (400.0, 10.0)] {
        rows.describe(scroll().height(height).content_insets(bars));
        assert_eq!(top(line), at);
        app.settle();
        assert_eq!(top(line), at);
    }
}

#[test]
fn a_mask_stays_where_it_is_while_what_it_shows_scrolls() {
    let (mut app, all) = screen();
    let (rows, line) = (Node::new(scroll().height(100.0)), card(300.0));
    let (mask, mark) = (Node::new(column().fill()), card(20.0));
    mask.append(mark);
    rows.append(line);
    rows.set_mask(mask);
    all.append(rows);
    app.settle();
    app.drag([50.0, 90.0], [50.0, 40.0], 0.5);
    app.settle();
    assert!(top(line) < -30.0);
    assert_eq!([top(mask), top(mark)], [0.0, 0.0]);
}

#[test]
fn a_picture_that_it_gets_goes_under_what_it_clips() {
    let (mut app, all) = screen();
    let (frame, inside) = (Node::new(column().size(40.0, 40.0).clip()), card(40.0));
    frame.append(inside);
    all.append(frame);
    app.settle();
    let pixels = Image::new(4, 4, vec![200; 64]).expect("a valid size");
    let picture = image(ImageSource::Pixels(pixels));
    frame.describe(picture.size(40.0, 40.0).clip());
    app.settle();
    let scene = app.scene();
    let layers = || scene.order().iter().map(|layer| &scene[*layer]);
    let picture = layers().position(|layer| !layer.pictures.rects().is_empty());
    let inside =
        layers().position(|layer| layer.quads.styles().iter().any(|quad| quad.fill == RED));
    assert!(
        picture.is_some() && picture < inside,
        "{picture:?} is not under {inside:?}"
    );
}

#[test]
fn a_drawing_may_become_the_first_image_of_an_app() {
    let (mut app, all) = screen();
    let drawing = Node::new(canvas(|_| {}).size(40.0, 40.0));
    all.append(drawing);
    app.settle();
    let pixels = Image::new(4, 4, vec![200; 64]).expect("a valid size");
    let file = ImageSource::Bytes(encode_png(&pixels).into());
    drawing.describe(image(file).size(40.0, 40.0));
    app.settle();
    let scene = app.scene();
    let mut layers = scene.order().iter().map(|layer| &scene[*layer]);
    assert!(layers.any(|layer| !layer.pictures.rects().is_empty()));
}

#[test]
fn what_scrolls_now_springs_to_its_end_once_the_element_it_was_in_is_gone() {
    let (mut app, all) = screen();
    let (before, lines) = (Node::new(column().clip()), Node::new(column()));
    let line = || Node::new(column().height(40.0).animate_layout(Spring::default()));
    let rest: Vec<_> = (0..8).map(|_| line()).collect();
    for line in &rest {
        lines.append(*line);
    }
    before.append(lines);
    all.append(before);
    app.settle();
    lines.describe(scroll().height(100.0));
    app.settle();
    all.append(lines);
    app.settle();
    app.drag([50.0, 90.0], [50.0, -400.0], 0.5);
    app.settle();
    for line in [rest[0], rest[1]] {
        line.set_layout(|line| line.height(10.0));
        app.settle();
        assert_eq!(top(rest[7]), 60.0);
        if before.is_alive() {
            before.remove();
            app.settle();
        }
    }
}

#[test]
fn a_field_keeps_its_focus_and_what_is_written_in_it() {
    let (mut app, all) = screen();
    let (value, sent) = (
        signal("one".to_string()),
        Rc::new(RefCell::new(String::new())),
    );
    let field = Node::new(text_input(value).size(200.0, 30.0));
    all.append(field);
    app.settle();
    app.tap_at(150.0, 15.0);
    app.type_text(" two");
    let told = Rc::clone(&sent);
    let submit = move |words: &str| *told.borrow_mut() = words.to_string();
    field.describe(text_input(value).font_size(30.0).on_submit(submit));
    let height = field.frame().expect("it is there").h;
    app.settle();
    assert!(height > 30.0 && field.frame().expect("it is there").h == height);
    app.type_text(" three");
    app.press_key(aratu_shell::Key::Enter, aratu_shell::Modifiers::default());
    assert_eq!(value.get(), "one two three");
    assert_eq!(*sent.borrow(), "one two three");
}

#[test]
fn what_it_did_and_read_before_ends() {
    let (mut app, all) = screen();
    let (count, ended, taps) = (signal(1), Rc::new(Cell::new(0)), Rc::new(Cell::new([0, 0])));
    let tap = |which: usize| {
        let taps = Rc::clone(&taps);
        move || {
            let mut all = taps.get();
            all[which] += 1;
            taps.set(all);
        }
    };
    let gone = Rc::clone(&ended);
    let card = Node::build(move || {
        let twice = memo(move || count.get() * 2);
        on_cleanup(move || gone.set(gone.get() + 1));
        column()
            .height(move || 20.0 * count.get() as f32)
            .child(text(move || format!("{} crabs", twice.get())))
    });
    card.describe(column().on_tap(tap(0)));
    all.append(card);
    app.settle();
    app.tap_at(50.0, 10.0);
    let height = move || 30.0 * count.get() as f32;
    card.describe(column().on_tap(tap(1)).height(height).background(RED));
    app.settle();
    app.tap_at(50.0, 10.0);
    assert_eq!(taps.get(), [1, 1]);
    count.set(3);
    app.settle();
    assert_eq!(card.frame().expect("it is there").h, 90.0);
    assert_eq!(app.read(), ["6 crabs"], "what is in it still reads");
    card.describe(column().height(10.0));
    app.settle();
    count.set(4);
    app.settle();
    assert_eq!(card.frame().expect("it is there").h, 10.0);
    assert_eq!((app.read(), ended.get()), (vec!["8 crabs".to_string()], 0));
    card.remove();
    app.settle();
    assert_eq!(ended.get(), 1);
}

#[test]
fn what_it_shows_stays_and_follows_the_new_one() {
    let (mut app, all) = screen();
    let (count, items, is_open) = (signal(1_usize), signal(vec![7]), signal(true));
    let words =
        |name: &'static str, index: Signal<usize>| move || format!("{name} {}", index.get());
    let rows = move |name| {
        let row = move |index| text(words(name, index));
        list(move || count.get(), 20.0, row).height(60.0)
    };
    let each = move |name| {
        let child = move |item| text(format!("{name} {item}"));
        column().each_value(move || items.get(), child)
    };
    let view = move |name| show(move || is_open.get(), move || text(name)).height(20.0);
    let [a_list, some, one] = [rows("row"), each("item"), view("shown")].map(Node::new);
    for node in [a_list, some, one] {
        all.append(node);
    }
    app.settle();
    let first = ["row 0", "item 7", "shown"];
    assert_eq!(app.read(), first);
    a_list.describe(rows("line"));
    some.describe(each("thing"));
    one.describe(view("seen"));
    app.settle();
    assert_eq!(app.read(), first);
    count.set(2);
    items.set(vec![8, 7]);
    is_open.set(false);
    app.settle();
    assert_eq!(app.read(), ["row 0", "line 1", "thing 8", "item 7"]);
    assert_eq!(all.frame().map(|frame| frame.h), Some(400.0));
    is_open.set(true);
    a_list.describe(list(1, 20.0, move |index| text(words("last", index))).height(60.0));
    app.settle();
    assert_eq!(app.read(), ["row 0", "thing 8", "item 7", "seen"]);
}

#[test]
fn its_shadow_and_its_color_follow_the_signals_of_the_new_one() {
    let (mut app, all) = screen();
    let (is_on, one) = (signal(false), card(30.0));
    all.append(one);
    app.settle();
    let color = move || if is_on.get() { GREEN } else { BLUE };
    let shadow = move || Shadow {
        blur: 5.0,
        color: color(),
        ..Shadow::default()
    };
    let shades = |app: &Headless| {
        let layers = app.scene().order().iter();
        let styles = layers.flat_map(|layer| app.scene()[*layer].quads.styles());
        let shades = styles.filter(|style| matches!(style.kind(), QuadKind::Shadow { .. }));
        shades.map(|style| style.fill).collect::<Vec<_>>()
    };
    one.describe(row().height(30.0).background(color).shadow(shadow));
    app.settle();
    assert_eq!((fill(&app, 10.0), shades(&app)), (BLUE, vec![BLUE]));
    is_on.set(true);
    app.settle();
    assert_eq!((fill(&app, 10.0), shades(&app)), (GREEN, vec![GREEN]));
    one.describe(row().height(30.0).background(RED));
    is_on.set(false);
    app.settle();
    let left = shades(&app)
        .into_iter()
        .filter(|shade| shade.0[3] > 0)
        .count();
    assert_eq!((fill(&app, 10.0), left), (RED, 0));
}

#[test]
fn a_hosted_view_stays_the_one_it_was() {
    let (mut app, all) = screen();
    let hosted = Node::new(native(NativeView::default()).size(40.0, 40.0));
    all.append(hosted);
    app.settle();
    assert_eq!(take_requests().native_views.len(), 1);
    hosted.describe(native(NativeView::default()).size(60.0, 40.0).radius(5.0));
    app.settle();
    assert!(take_requests().native_views.is_empty());
    let layers = app.scene().order().iter().map(|layer| &app.scene()[*layer]);
    let views: Vec<_> = layers.filter_map(Layer::native_view).collect();
    assert_eq!(
        (views[0].rect.w, views[0].style.radii().largest()),
        (60.0, 5.0)
    );
    hosted.describe(row().size(60.0, 40.0));
    app.settle();
    assert_eq!(take_requests().native_views.len(), 1);
}

#[test]
fn a_text_changes_its_words_and_its_style_at_once() {
    let (mut app, all) = screen();
    let words = Node::new(text("the crab").font_size(10.0));
    words.describe(text("the crab").font_size(12.0));
    all.append(words);
    app.settle();
    let size = |node: Node| {
        let frame = node.frame().expect("it is there");
        [frame.w, frame.h]
    };
    let [_, small] = size(words);
    words.describe(text("the crabs").font_size(24.0));
    let [_, large] = size(words);
    assert!(large > 1.8 * small);
    app.settle();
    assert_eq!(
        (app.read(), size(words)[1]),
        (vec!["the crabs".into()], large)
    );
}

#[test]
#[should_panic(expected = "keeps its children")]
fn it_is_described_without_children() {
    let (mut app, all) = screen();
    all.append(card(9.0));
    app.settle();
    let outer = card(9.0);
    outer.describe(column().child(text("inside")));
}

#[test]
#[should_panic(expected = "a text stays a text")]
fn a_text_does_not_become_a_box() {
    Node::new(text("words")).describe(column());
}

#[test]
#[should_panic(expected = "hold it with `Node::new`")]
fn what_was_described_in_another_is_not_described_apart() {
    let (_app, all) = screen();
    all.describe(column());
}

#[test]
fn what_a_new_description_reads_counts_before_it_is_drawn() {
    let (mut app, all) = screen();
    let holder = Node::new(row());
    let line = Node::new(text("one"));
    holder.append(line);
    all.append(holder);
    app.settle();
    let width = |line: Node| line.frame().expect("it is there").w;
    let short = width(line);
    let words = signal("one more word".to_owned());
    line.describe(text(move || words.get()));
    let told = width(line);
    assert!(told > 2.0 * short);
    app.settle();
    assert_eq!(width(line), told);
}

fn material_changes() -> Vec<(u32, String)> {
    let changes = take_requests().native_views.into_iter();
    changes
        .map(|(number, view)| (number, format!("{view:?}")))
        .collect()
}

fn shows(material: Material) -> (u32, String) {
    (0, format!("Some({material:?})"))
}

#[cfg(target_vendor = "apple")]
#[test]
fn it_gets_another_material_in_its_place_and_its_background_without_one() {
    let (mut app, all) = screen();
    let bar = || row().size(120.0, 40.0).background(RED);
    let sheet = Node::new(bar());
    sheet.append(Node::new(text("Words")));
    all.append(sheet);
    app.settle();
    let mut describe = |element: Element| {
        sheet.describe(element);
        app.settle();
        let scene = app.scene();
        let order = || scene.order().iter().map(|id| &scene[*id]);
        let glass = order().position(|layer| layer.native_view().is_some());
        let has_letters = |layer: &Layer| layer.glyphs.rects().iter().any(|rect| rect.w > 0.0);
        let words = order().position(has_letters);
        let fill = quad_at(scene, 100.0, 35.0).1.fill;
        (
            material_changes(),
            glass.is_some(),
            glass < words,
            fill == RED,
        )
    };
    let glass = describe(bar().material(Material::GLASS));
    assert_eq!(glass, (vec![shows(Material::GLASS)], true, true, false));
    let thin = describe(bar().material(Material::THIN));
    assert_eq!(thin, (vec![shows(Material::THIN)], true, true, false));
    let none = describe(bar());
    assert_eq!(none, (vec![(0, "None".into())], false, true, true));
    let glass = describe(bar().material(|| Material::GLASS));
    assert_eq!(glass, (vec![shows(Material::GLASS)], true, true, false));
}

#[cfg(target_vendor = "apple")]
#[test]
fn a_view_of_the_app_and_a_material_take_the_place_of_each_other() {
    let (mut app, all) = screen();
    let view = || native(NativeView::default()).size(50.0, 50.0);
    let place = Node::new(view());
    all.append(place);
    app.settle();
    let none = || (0, "None".into());
    let some = || (0, "Some(NativeView)".into());
    assert_eq!(material_changes(), [some()]);
    let here = |app: &Headless| native_views::native_view_at(app.scene(), 25.0, 25.0);
    assert!(here(&app).is_some());
    place.describe(row().size(50.0, 50.0).material(Material::THICK));
    app.settle();
    assert_eq!(material_changes(), [none(), shows(Material::THICK)]);
    assert_eq!(here(&app), None);
    place.describe(view());
    app.settle();
    assert_eq!(material_changes(), [none(), some()]);
    assert!(here(&app).is_some());
}

#[test]
fn what_is_said_of_it_is_told_again_once_that_changes() {
    let (mut app, all) = screen();
    let button = || row().height(40.0);
    let node = Node::new(button().accessibility_label("Play"));
    all.append(node);
    app.settle();
    let mut is_told = |element: Element| {
        take_requests();
        node.describe(element);
        app.settle();
        take_requests().says_something_else
    };
    assert!(is_told(button().accessibility_label("Pause")));
    assert!(is_told(button()), "it has no name");
    assert!(!is_told(button()));
}

#[test]
fn what_has_children_of_its_own_is_hidden_as_it_was_described_last() {
    let list = || column().each(|| vec![1], |it| *it, |_| text("an item"));
    let note = || show(|| true, || text("a note"));
    let (items, shown) = (Node::new(list()), Node::new(note()));
    let (mut app, all) = screen();
    all.append(items);
    all.append(shown);
    app.settle();
    assert_eq!(app.read(), ["an item", "a note"]);
    items.describe(list().hidden(true));
    shown.describe(note().hidden(true));
    app.settle();
    assert!(app.read().is_empty(), "{:?}", app.read());
    items.describe(list());
    shown.describe(note());
    app.settle();
    assert_eq!(app.read(), ["an item", "a note"]);
    items.set_layout(|it| it.hidden(true));
    app.settle();
    assert_eq!(app.read(), ["a note"]);
}

#[test]
fn what_is_shown_at_times_stays_hidden_when_it_is_asked_where_it_is() {
    let (mut app, all) = screen();
    let note = Node::new(show(|| true, || text("a note")).hidden(true));
    all.append(note);
    note.frame();
    app.settle();
    assert!(app.read().is_empty());
    note.describe(show(|| true, || text("a note")).hidden(true));
    note.frame();
    app.settle();
    assert!(app.read().is_empty());
}

#[test]
fn a_finger_finds_a_scroll_that_only_clipped_before_and_has_nothing_yet() {
    let (mut app, all) = screen();
    let page = Node::new(column().height(100.0).clip());
    all.append(page);
    app.settle();
    page.describe(scroll().height(100.0));
    app.settle();
    let found = testing::nodes_under(app.scene(), [50.0, 50.0]);
    assert_eq!(found.first(), Some(&page));
}

#[test]
fn what_scrolls_now_and_only_clipped_before_is_under_what_is_in_it() {
    let (mut app, all) = screen();
    let page = Node::new(column().height(100.0).clip());
    let moved = Node::new(row().height(40.0).background(RED).offset([0.0, 5.0]));
    let words = Node::new(text("over it"));
    page.append(moved);
    page.append(words);
    all.append(page);
    app.settle();
    words.remove();
    page.describe(scroll().height(100.0));
    app.settle();
    let found = testing::nodes_under(app.scene(), [50.0, 20.0]);
    assert_eq!(found.first(), Some(&moved));
}

#[test]
fn what_is_described_hidden_while_it_is_empty_stays_so_once_it_is_not() {
    let (is_there, item) = (signal(true), Node::new(text("an item")));
    let note = move || show(is_there, move || column().child(text("a note")).node(item));
    let shown = Node::new(note());
    let (mut app, all) = screen();
    all.append(shown);
    app.settle();
    assert_eq!(app.read(), ["a note", "an item"]);
    is_there.set(false);
    shown.describe(note().hidden(true));
    app.settle();
    is_there.set(true);
    app.settle();
    assert!(app.read().is_empty(), "{:?}", app.read());
}

#[test]
fn what_floats_in_it_is_cut_at_a_border_that_comes_while_something_moves() {
    let (mut app, all) = screen();
    let shared = row()
        .size(20.0, 20.0)
        .shared_element(|| "mark", Spring::default());
    let by = signal(0.0);
    all.append(Node::new(shared.offset(move || [by.get(), 0.0])));
    let rows = Node::new(scroll().height(100.0));
    rows.append(card(300.0));
    rows.append(Node::new(column().absolute().inset(0.0).background(GREEN)));
    all.append(rows);
    app.settle();
    animate(by, 90.0, 1.0);
    app.play(0.2);
    rows.describe(scroll().height(100.0).border(4.0, BLUE));
    app.take_back();
    app.settle();
    let floats = |layer: &&Layer| layer.quads.styles().iter().any(|style| style.fill == GREEN);
    let layer = app.scene().layers().iter().find(floats).expect("its layer");
    let clip = layer.placement().clip.expect("the scroll cuts it").rect;
    assert_eq!([clip.x, clip.w, clip.h], [4.0, 392.0, 92.0]);
}
