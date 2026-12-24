mod random;

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Instant;

use aratu_scene::{Image, ImageStyle, Rect, Scene};

use super::{BLUE, GREEN, RED, quad_at};
use crate::host::memory::nodes_in_use;
use crate::host::{flush, testing};
use crate::{
    Element, Headless, ImageSource, NativeView, Node, column, effect, element_ref, image, list,
    memo, native, on_cleanup, row, scroll, show, signal, text,
};

const VIEW: (f32, f32) = (400.0, 800.0);

fn flush(scene: &mut Scene) {
    let (_, _, scale) = testing::view();
    flush::flush(scene, VIEW.0, VIEW.1, scale);
}

fn screen() -> (Headless, Node) {
    let all = element_ref();
    let app = Headless::new(400.0, 400.0, 1.0, move || column().fill().reference(all));
    (app, all.node().expect("it is mounted"))
}

fn card(height: f32) -> Node {
    Node::new(column().height(height).background(RED))
}

#[test]
fn nodes_are_put_in_any_order_and_show_in_that_of_the_tree() {
    let words = |scene: &mut Headless| scene.read().join(" ");
    let (mut app, list) = screen();
    let [one, two, three, four] = ["one", "two", "three", "four"].map(|word| {
        let line = Node::new(row());
        line.append(Node::new(text(word)));
        line
    });
    list.append(two);
    list.append(four);
    list.insert_before(one, two);
    app.settle();
    assert_eq!(words(&mut app), "one two four");
    list.insert_before(three, four);
    list.append(one);
    app.settle();
    assert_eq!(words(&mut app), "two three four one");
    four.remove();
    list.insert_before(one, two);
    app.settle();
    assert_eq!(words(&mut app), "one two three");
    assert!(!four.is_alive() && one.is_alive());
}

#[test]
fn a_place_is_told_before_anything_is_drawn() {
    let (mut app, all) = screen();
    let (first, second) = (card(30.0), card(20.0));
    let mark = Node::new(row().size(8.0, 6.0));
    second.set_layout(|layout| layout.padding(5.0));
    second.append(mark);
    all.append(second);
    assert_eq!(mark.frame(), Some(Rect::new(5.0, 5.0, 8.0, 6.0)));
    all.insert_before(first, second);
    assert_eq!(mark.frame(), Some(Rect::new(5.0, 35.0, 8.0, 6.0)));
    assert!(app.scene().hit_test(5.0, 10.0).is_none(), "nothing yet");
    app.settle();
    assert_eq!(mark.frame(), Some(Rect::new(5.0, 35.0, 8.0, 6.0)));
    assert_eq!(quad_at(app.scene(), 5.0, 35.0).0.y, 30.0);
    first.remove();
    assert_eq!(mark.frame(), Some(Rect::new(5.0, 5.0, 8.0, 6.0)));
    assert_eq!((first.frame(), card(9.0).frame()), (None, None));
}

#[test]
fn a_place_in_what_scrolls_is_where_it_shows() {
    let (mut app, all) = screen();
    let rows = Node::new(scroll().height(100.0));
    all.append(rows);
    let cards: Vec<_> = (0..10).map(|_| card(50.0)).collect();
    for card in &cards {
        rows.append(*card);
    }
    app.settle();
    app.drag([50.0, 90.0], [50.0, 30.0], 0.5);
    app.settle();
    let told = |at: usize| cards[at].frame().expect("it is there").y;
    let drawn = quad_at(app.scene(), 50.0, 10.0).0.y;
    assert!(told(0) < -40.0 && (0..10).any(|at| told(at) == drawn));
    let before = told(3);
    rows.append(card(50.0));
    assert_eq!(told(3), before);
}

#[test]
fn a_background_that_comes_late_is_under_what_is_inside() {
    let (mut app, all) = screen();
    let (outer, inner) = (Node::new(column().padding(10.0)), card(40.0));
    outer.append(inner);
    inner.append(Node::new(column().size(20.0, 20.0).background(BLUE)));
    all.append(outer);
    app.settle();
    let colors = |app: &Headless| {
        [[2.0, 2.0], [15.0, 15.0], [300.0, 15.0]].map(|[x, y]| {
            let hit = app.scene().hit_test(x, y)?;
            Some(app.scene()[hit.layer].quads.style(hit.quad)?.fill)
        })
    };
    assert_eq!(colors(&app), [None, Some(BLUE), Some(RED)]);
    outer.set_background(GREEN);
    app.settle();
    assert_eq!(colors(&app), [Some(GREEN), Some(BLUE), Some(RED)]);
}

#[test]
fn a_picture_and_a_hosted_view_are_rounded_late() {
    let (mut app, all) = screen();
    let pixels = Image::new(4, 4, vec![200; 64]).expect("a valid size");
    let picture = Node::new(image(ImageSource::Pixels(pixels)).size(40.0, 40.0));
    let hosted = Node::new(native(NativeView::default()).size(40.0, 40.0));
    all.append(picture);
    all.append(hosted);
    app.settle();
    picture.set_radius(6.0);
    hosted.set_radius(7.0);
    app.settle();
    let layers = app.scene().order().iter().map(|layer| &app.scene()[*layer]);
    let radii = layers.flat_map(|layer| {
        let pictures = layer
            .pictures
            .styles()
            .iter()
            .map(ImageStyle::corner_radius);
        pictures.chain(layer.native_view().map(|view| view.style.corner_radius()))
    });
    assert_eq!(radii.collect::<Vec<_>>(), [6.0, 7.0]);
}

#[test]
fn a_node_that_is_gone_does_nothing_and_leaves_nothing() {
    let (mut app, all) = screen();
    app.settle();
    let before = nodes_in_use();
    let (shown, unused) = (card(30.0), card(30.0));
    let inside = Node::new(text("inside"));
    shown.append(inside);
    unused.append(Node::new(text("never shown")));
    all.append(shown);
    app.settle();
    shown.remove();
    unused.remove();
    app.settle();
    assert_eq!(nodes_in_use(), before);
    for gone in [shown, inside, unused] {
        assert!(!gone.is_alive());
        gone.set_text("again");
        gone.set_background(BLUE);
        gone.append(all);
        all.append(gone);
        gone.remove();
    }
    app.settle();
    assert!(app.read().is_empty());
    assert_eq!(nodes_in_use(), before);
}

#[test]
fn what_a_node_reads_ends_with_it() {
    let (mut app, all) = screen();
    let (count, log) = (signal(1), Rc::new(RefCell::new(Vec::new())));
    let told = Rc::clone(&log);
    let counter = Node::build(move || {
        let twice = memo(move || count.get() * 2);
        let ended = Rc::clone(&told);
        effect(move || told.borrow_mut().push(count.get().to_string()));
        on_cleanup(move || ended.borrow_mut().push("ended".into()));
        let more = show(
            move || count.get() > 1,
            move || text(move || format!("and {twice:?}", twice = twice.get())),
        );
        column()
            .child(text(move || format!("{} crabs", count.get())))
            .child(more)
    });
    let plain = Node::new(text(move || format!("{} in all", count.get())));
    all.append(counter);
    all.append(plain);
    app.settle();
    assert_eq!(app.read(), ["1 crabs", "1 in all"]);
    count.set(2);
    app.settle();
    assert_eq!(app.read(), ["2 crabs", "and 4", "2 in all"]);
    counter.remove();
    app.settle();
    let other = card(20.0);
    other.append(Node::new(text("in its place")));
    all.append(other);
    app.settle();
    count.set(3);
    app.settle();
    assert_eq!(app.read(), ["3 in all", "in its place"]);
    assert_eq!(*log.borrow(), ["1", "2", "ended"]);
    plain.remove();
    app.settle();
    count.set(4);
    app.settle();
    assert_eq!(app.read(), ["in its place"]);
}

#[test]
fn nodes_go_into_what_is_described_and_lists_into_nodes() {
    let line = Node::new(row());
    line.append(Node::new(text("by hand")));
    let mut app = Headless::new(400.0, 400.0, 1.0, move || {
        column()
            .child(text("before"))
            .node(line)
            .child(text("after"))
    });
    assert_eq!(app.read(), ["before", "by hand", "after"]);
    let rows = Node::build(|| {
        list(3, 20.0, |row| text(move || format!("row {}", row.get()))).size(100.0, 60.0)
    });
    line.append(rows);
    app.settle();
    assert_eq!(
        app.read(),
        ["before", "by hand", "row 0", "row 1", "row 2", "after"]
    );
}

#[test]
#[should_panic(expected = "an element does not go inside itself")]
fn a_node_does_not_go_inside_itself() {
    let (outer, inner) = (card(9.0), card(9.0));
    outer.append(inner);
    inner.append(outer);
}

#[test]
#[should_panic(expected = "a text has no children")]
fn a_text_takes_no_node() {
    Node::new(text("words")).append(card(9.0));
}

#[test]
#[should_panic(expected = "goes before another of the same parent")]
fn a_node_goes_before_one_of_the_same_parent() {
    let (one, other) = (card(9.0), card(9.0));
    one.insert_before(card(9.0), other);
}

#[test]
#[should_panic(expected = "a node is in one place")]
fn a_node_is_described_in_one_place() {
    let (_app, all) = screen();
    let one = card(9.0);
    all.append(one);
    drop(column().node(one));
}

#[test]
#[ignore = "prints timings"]
fn time_a_thousand_rows() {
    fn row_of(index: usize, line: impl Fn(Element, Vec<Element>) -> Element) -> Element {
        let words = |words: String| text(words).font_size(14.0);
        let title = [
            words(format!("Row {index}")),
            words(format!("About {index}")),
        ];
        let title = line(column().grow(1.0).gap(2.0), title.into());
        let mark = column().size(36.0, 36.0).radius(18.0).background(BLUE);
        let end = column().height(1.0).background(GREEN);
        let all = vec![mark, title, words(format!("{index}:00")), end];
        line(
            row().height(44.0).gap(12.0).padding(4.0).background(RED),
            all,
        )
    }
    let median = |mut act: Box<dyn FnMut()>| {
        let mut times: Vec<_> = (0..31)
            .map(|_| {
                let start = Instant::now();
                act();
                start.elapsed()
            })
            .collect();
        times.sort_unstable();
        times[15]
    };
    let show = |build: fn() -> Element| drop(Headless::new(400.0, 800.0, 3.0, build));
    let described = median(Box::new(move || {
        show(|| {
            let rows = (0..1_000).map(|index| row_of(index, Element::children));
            column().fill().children(rows)
        });
    }));
    let by_hand = median(Box::new(move || {
        show(|| {
            let all = Node::new(column());
            for index in 0..1_000 {
                let hold = |parent: Element, inside: Vec<Element>| {
                    let inside = inside.into_iter().map(Node::new);
                    inside.fold(parent, Element::node)
                };
                all.append(Node::new(row_of(index, hold)));
            }
            column().fill().node(all)
        });
    }));
    let (mut app, all) = screen();
    let lines: Vec<_> = (0..1_000).map(|_| Node::new(text("before"))).collect();
    for line in &lines {
        all.append(*line);
    }
    app.settle();
    let mut turn = 0;
    let one = median(Box::new(move || {
        turn += 1;
        lines[500].set_text(turn.to_string());
        app.advance(1.0 / 120.0);
    }));
    println!("described {described:?}, by hand {by_hand:?}, then one text {one:?}");
}
