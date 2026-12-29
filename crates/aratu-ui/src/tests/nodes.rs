mod animated;
mod aside;
mod carried;
mod content;
mod covered;
mod described_again;
mod direction;
mod following;
mod overlays;
mod random;
mod turned;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Instant;

use aratu_scene::{Image, Rect, Scene};

use super::marks::marks;
use super::{BLUE, GREEN, RED, quad_at};
use crate::host::memory::nodes_in_use;
use crate::host::{flush, testing};
use crate::{
    Corners, Element, Gradient, Headless, ImageSource, Insets, NativeView, Node, column, effect,
    element_ref, image, list, memo, mount, native, on_cleanup, row, scroll, show, signal, text,
    text_input,
};

const VIEW: (f32, f32) = (400.0, 800.0);

fn flush(scene: &mut Scene) -> usize {
    let (_, _, scale) = testing::view();
    flush::flush(scene, VIEW.0, VIEW.1, scale)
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
fn what_an_element_reads_for_its_size_counts_before_it_is_drawn() {
    let (mut app, all) = screen();
    let (words, width) = (signal("two words".to_owned()), signal(70.0));
    let reads = Rc::new(Cell::new(0));
    let read = Rc::clone(&reads);
    let line = Node::new(row().child(text(move || {
        read.set(read.get() + 1);
        words.get()
    })));
    let bar = Node::new(row().size(5.0, 5.0));
    bar.append(Node::new(row().width(width).height(3.0)));
    let field = Node::build(|| text_input(signal("Hi".into())));
    let hint = Node::build(|| text_input(signal(String::new())).placeholder("a name"));
    let nodes = [line, bar, field, hint];
    let away = Node::new(text(move || words.get()));
    for node in nodes {
        let holder = Node::new(row());
        holder.append(node);
        all.append(holder);
    }
    let before = nodes.map(|node| node.frame().expect("it is in place"));
    assert!(before[0].w > 40.0 && before[2].w > 10.0 && before[3].w > 30.0);
    assert_eq!((away.frame(), reads.get()), (None, 1));
    app.settle();
    let after = nodes.map(|node| node.frame().expect("it is there"));
    assert_eq!((before, reads.get()), (after, 1));
    words.set("one".into());
    assert_eq!(app.read()[0], "one");
    assert_eq!(reads.get(), 2);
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
fn a_border_that_comes_late_is_under_what_is_inside() {
    let (mut app, all) = screen();
    let line = Insets {
        bottom: 1.0,
        ..Insets::default()
    };
    let ground = column().height(40.0).gradient(Gradient::new([RED, BLUE]));
    let frame = Node::new(ground.border_edges(line, RED));
    frame.append(card(20.0));
    all.append(frame);
    app.settle();
    frame.set_border(1.0, BLUE);
    app.settle();
    let (place, style) = quad_at(app.scene(), 50.0, 10.0);
    assert_eq!((place.h, style.fill), (20.0, RED));
}

#[test]
fn an_element_on_the_screen_goes_into_a_new_one_whichever_is_put_first() {
    for is_there in [true, false] {
        let (mut app, all) = screen();
        let (one, other) = (card(30.0), card(40.0));
        all.append(one);
        all.append(other);
        app.settle();
        let around = Node::new(column().padding(10.0).background(GREEN));
        if is_there {
            all.insert_before(around, one);
        }
        around.append(one);
        if !is_there {
            all.insert_before(around, other);
        }
        assert_eq!(one.frame(), Some(Rect::new(10.0, 10.0, 380.0, 30.0)));
        app.settle();
        let fills = [5.0, 15.0, 45.0, 60.0].map(|y| quad_at(app.scene(), 50.0, y).1.fill);
        assert_eq!(fills, [GREEN, RED, GREEN, RED]);
    }
}

#[test]
fn what_went_into_an_element_that_never_came_leaves_with_it() {
    let (mut app, all) = screen();
    app.settle();
    let before = nodes_in_use();
    let (one, unused) = (card(30.0), card(30.0));
    all.append(one);
    app.settle();
    unused.append(one);
    unused.remove();
    app.settle();
    assert!(!one.is_alive() && app.scene().hit_test(10.0, 10.0).is_none());
    assert_eq!(nodes_in_use(), before);
}

#[test]
fn an_element_on_the_screen_waits_in_one_that_comes_later() {
    let (mut app, all) = screen();
    let later = Node::new(column().padding(10.0).background(GREEN));
    let one = card(30.0);
    all.append(one);
    app.settle();
    later.append(one);
    app.settle();
    assert_eq!(one.frame(), None);
    assert!(app.scene().hit_test(50.0, 15.0).is_none());
    all.append(later);
    app.settle();
    let fills = [5.0, 15.0].map(|y| quad_at(app.scene(), 50.0, y).1.fill);
    assert_eq!(fills, [GREEN, RED]);
}

#[test]
fn an_element_that_fades_and_moves_late_keeps_what_goes_on_in_it() {
    let (mut app, all) = screen();
    let value = signal(String::new());
    let field = Node::build(move || text_input(value).size(100.0, 30.0));
    let rows = Node::new(scroll().height(60.0));
    let lines: Vec<_> = (0..10).map(|_| card(20.0)).collect();
    for line in &lines {
        rows.append(*line);
    }
    let outer = Node::new(column().padding(10.0));
    outer.append(field);
    outer.append(rows);
    all.append(outer);
    app.settle();
    app.drag([50.0, 90.0], [50.0, 50.0], 0.5);
    app.settle();
    let top = |line: Node| line.frame().expect("it is there").y;
    let scrolled = top(lines[0]);
    assert!(scrolled < 40.0);
    app.tap_at(50.0, 25.0);
    app.type_text("ab");
    outer.set_opacity(0.5);
    outer.set_offset([0.0, 7.0]);
    assert_eq!(top(lines[0]), scrolled + 7.0);
    app.settle();
    app.type_text("c");
    assert_eq!(value.get(), "abc");
    assert_eq!(top(lines[0]), scrolled + 7.0);
}

#[test]
fn what_an_element_shows_goes_along_when_it_moves_late() {
    let shown = element_ref();
    let mark = || row().size(9.0, 11.0).background(RED);
    let faded = column().padding(3.0).margin(-3.0).opacity(0.9);
    let root = faded.child(show(|| true, mark).reference(shown));
    let mut scene = Scene::new();
    mount(&mut scene, root, VIEW.0, VIEW.1, 1.0);
    let node = shown.node().expect("it is mounted");
    node.set_offset([0.0, 25.0]);
    flush(&mut scene);
    let (mark, _) = quad_at(&scene, 7.0, 32.0);
    assert_eq!(mark, Rect::new(0.0, 25.0, 9.0, 11.0));
}

#[test]
fn what_floats_in_what_an_element_shows_goes_along() {
    let (mut app, all) = screen();
    let pages = [scroll(), scroll()].map(|page| Node::new(page.height(100.0)));
    for page in pages {
        all.append(page);
    }
    let badge = || row().absolute().size(20.0, 20.0).background(BLUE);
    let content = show(|| true, move || row().child(badge()));
    let card = Node::new(row().height(40.0).background(RED).child(content));
    pages[0].append(card);
    app.settle();
    pages[1].append(card);
    app.settle();
    assert_eq!(quad_at(app.scene(), 10.0, 110.0).1.fill, BLUE);
    pages[0].remove();
    app.settle();
    assert_eq!(quad_at(app.scene(), 10.0, 10.0).1.fill, BLUE);
}

#[test]
fn a_selection_goes_along_with_its_text() {
    let (mut app, all) = screen();
    let words = Node::new(text("the crab goes").selectable());
    let outer = Node::new(column().padding(20.0));
    outer.append(words);
    all.append(outer);
    app.settle();
    app.hold("the crab goes");
    let seen = |app: &Headless| {
        let marks = marks(app.scene(), true).into_iter();
        let mut marks: Vec<_> = marks.map(|mark| mark.look[..6].to_vec()).collect();
        marks.sort_unstable();
        (app.selected(), marks)
    };
    let before = seen(&app);
    assert!(before.0.as_ref().is_some_and(|words| !words.is_empty()));
    outer.set_opacity(0.5);
    app.settle();
    assert_eq!(seen(&app), before);
}

#[test]
fn an_element_becomes_absolute_and_goes_back_into_the_flow() {
    let (mut app, all) = screen();
    let (one, other) = (card(30.0), Node::new(row().height(40.0).background(BLUE)));
    all.append(one);
    all.append(other);
    app.settle();
    let fills = |app: &Headless| [5.0, 35.0].map(|y| quad_at(app.scene(), 50.0, y).1.fill);
    assert_eq!(fills(&app), [RED, BLUE]);
    one.set_layout(|it| it.absolute().width(100.0).top(25.0));
    app.settle();
    assert_eq!(fills(&app), [BLUE, RED]);
    one.set_layout(|_| column().height(30.0));
    app.settle();
    assert_eq!(fills(&app), [RED, BLUE]);
}

#[test]
fn a_place_is_told_with_the_scale_and_the_offset_around_it() {
    let (mut app, all) = screen();
    let (outer, inner) = (Node::new(column().size(100.0, 100.0)), card(20.0));
    outer.append(inner);
    all.append(outer);
    app.settle();
    outer.set_scale(0.5);
    outer.set_offset([10.0, 0.0]);
    let place = Rect::new(35.0, 25.0, 50.0, 10.0);
    assert_eq!(inner.frame(), Some(place));
    app.settle();
    assert_eq!(inner.frame(), Some(place));
    let fills = [20.0, 30.0].map(|y| {
        let hit = app.scene().hit_test(40.0, y)?;
        Some(app.scene()[hit.layer].quads.style(hit.quad)?.fill)
    });
    assert_eq!(fills, [None, Some(RED)]);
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
            .map(|style| style.radii().largest());
        pictures.chain(layer.native_view().map(|view| view.style.radii().largest()))
    });
    assert_eq!(radii.collect::<Vec<_>>(), [6.0, 7.0]);
}

#[test]
fn a_corner_is_rounded_by_hand_apart_from_the_others() {
    let (mut app, all) = screen();
    let bubble = Node::new(
        row()
            .size(60.0, 40.0)
            .background(RED)
            .corners(Corners::LEFT),
    );
    all.append(bubble);
    let mut radii = |change: &dyn Fn()| {
        change();
        app.settle();
        quad_at(app.scene(), 30.0, 20.0).1.radii().to_array()
    };
    let bottom = Corners::BOTTOM;
    assert_eq!(radii(&|| bubble.set_radius(9.0)), [9.0, 0.0, 9.0, 0.0]);
    let other = radii(&|| bubble.set_corner_radius(bottom, 3.0));
    assert_eq!(other, [9.0, 0.0, 3.0, 3.0]);
    assert_eq!(radii(&|| bubble.set_radius(5.0)), [5.0, 0.0, 5.0, 5.0]);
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
fn what_leaves_before_it_was_shown_reads_nothing() {
    let (mut app, all) = screen();
    let (count, ended) = (signal(1), Rc::new(Cell::new(0)));
    let crabs = || {
        let ended = Rc::clone(&ended);
        Node::build(move || {
            on_cleanup(move || ended.set(ended.get() + 1));
            text(move || format!("{} crabs", count.get()))
        })
    };
    let outer = card(30.0);
    all.append(outer);
    app.settle();
    outer.append(crabs());
    outer.remove();
    crabs().remove();
    all.append(Node::new(text("after")));
    app.settle();
    count.set(2);
    app.settle();
    assert_eq!((app.read(), ended.get()), (vec!["after".into()], 2));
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
fn one_that_first_fades_is_placed_without_those_around_it() {
    let mut scene = Scene::new();
    let all = element_ref();
    let root = column().fill().reference(all);
    mount(&mut scene, root, VIEW.0, VIEW.1, 1.0);
    let all = all.node().expect("it is mounted");
    let rows: Vec<Node> = (0..40).map(|_| card(10.0)).collect();
    for row in &rows {
        all.append(*row);
    }
    assert_eq!(flush(&mut scene), 41, "all of them, in a new place");
    rows[7].set_opacity(0.5);
    assert_eq!(flush(&mut scene), 1, "nothing else has another place");
    rows[7].set_opacity(0.6);
    assert_eq!(flush(&mut scene), 0);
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

#[test]
fn what_goes_into_a_hidden_element_goes_out_of_sight() {
    let (mut app, all) = screen();
    let [place, waiting] = [false, true].map(|is_hidden| {
        let half = Node::new(column().fill().hidden(is_hidden));
        all.append(half);
        half
    });
    let content = Node::new(column().fill().background(RED).child(text("moved")));
    let mut look = |side: Option<f32>, when: &str| {
        let size = content.frame().map(|frame| [frame.w, frame.h]);
        let expected = side.map(|side| [side; 2]);
        assert_eq!(size, expected, "{when}, before anything is drawn");
        app.settle();
        let is_in_sight = side == Some(400.0);
        assert_eq!(app.read().len(), usize::from(is_in_sight), "{when}, read");
        let boxes = marks(app.scene(), false);
        assert_eq!(boxes.is_empty(), !is_in_sight, "{when}, shown");
    };
    place.append(content);
    look(Some(400.0), "in place");
    waiting.append(content);
    look(Some(0.0), "moved into a hidden one");
    let [around, another] = [(); 2].map(|()| Node::new(column().fill()));
    around.append(content);
    place.append(around);
    look(Some(400.0), "back in place, in a new one");
    another.append(content);
    look(None, "in one that is nowhere");
    waiting.append(another);
    look(Some(0.0), "along with it");
    around.remove();
    place.append(another);
    look(Some(400.0), "and back");
}
