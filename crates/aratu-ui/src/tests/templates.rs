use std::time::Instant;

use aratu_scene::{Image, Scene};

use super::marks::marks;
use super::{BLUE, GREEN, RED};
use crate::host::memory::memory_use;
use crate::host::{environment, flush, testing};
use crate::{
    Align, Corners, Element, Gradient, Headless, ImageSource, Insets, Node, Shadow, Spring,
    Template, column, element_ref, image, list, mount, row, signal, text,
};

const VIEW: (f32, f32) = (400.0, 800.0);

fn screen() -> (Headless, Node) {
    let all = element_ref();
    let app = Headless::new(VIEW.0, VIEW.1, 1.0, move || column().fill().reference(all));
    (app, all.node().expect("it is mounted"))
}

fn card(title: &str) -> Element {
    let pixels = Image::new(2, 2, vec![90; 16]).expect("four texels");
    let badge = row().absolute().right(-4.0).top(-4.0).size(12.0, 12.0);
    let picture = image(ImageSource::Pixels(pixels)).size(40.0, 30.0);
    let shade = Gradient::new([RED, BLUE, RED]).angle(1.0);
    let shadow = Shadow {
        color: GREEN,
        blur: 4.0,
        ..Shadow::default()
    };
    let words = column().grow(1.0).max_width(180.0).margin(3.0);
    row()
        .padding(8.0)
        .gap(6.0)
        .align(Align::Center)
        .background(GREEN)
        .radius(6.0)
        .shadow(shadow)
        .child(picture.clip().child(badge.background(RED).radius(6.0)))
        .child(
            words
                .border_edges(Insets::bottom(1.0), BLUE)
                .child(text(title).font_size(17.0).color(BLUE))
                .child(text("always the same").opacity(0.5)),
        )
        .child(
            row()
                .size(9.0, 20.0)
                .corners(Corners::TOP)
                .radius(4.0)
                .gradient(shade),
        )
}

#[test]
fn a_copy_looks_as_what_the_template_was_made_of() {
    let looks = |root: Element| {
        let mut scene = Scene::new();
        mount(&mut scene, root, VIEW.0, VIEW.1, 2.0);
        marks(&scene, true)
    };
    let described = looks(column().fill().child(card("Ana")).child(card("Bia")));
    let template = Template::new(card(""));
    let [ana, bia] = ["Ana", "Bia"].map(|name| {
        let copy = template.copy();
        copy.nth(4).set_text(name);
        copy
    });
    assert_eq!(looks(column().fill().node(ana).node(bia)), described);
}

#[test]
fn a_copy_runs_the_way_that_the_template_was_told_to() {
    let line = || {
        let line = row().right_to_left().width(100.0);
        line.child(row().size(10.0, 10.0).background(RED))
    };
    let mut app = Headless::new(VIEW.0, VIEW.1, 1.0, move || {
        let lines = column().align(Align::Start).child(line());
        lines.node(Template::new(line()).copy())
    });
    let picture = app.picture();
    let is_red = |x: usize, y: usize| picture.pixels()[(y * 400 + x) * 4..][..3] == [255, 0, 0];
    for y in [5, 15] {
        assert_eq!([is_red(5, y), is_red(95, y)], [false, true], "line {y}");
    }
}

#[test]
fn the_numbers_of_a_copy_follow_each_other_and_each_changes_alone() {
    let (mut app, all) = screen();
    let line = row()
        .height(20.0)
        .child(text("one"))
        .child(row().child(text("two")));
    let template = Template::new(line.child(text("three")));
    assert_eq!(template.count(), 5);
    let copies: Vec<Node> = (0..3).map(|_| template.copy()).collect();
    for copy in &copies {
        all.append(*copy);
    }
    let numbers: Vec<u64> = (0..5).map(|place| copies[1].nth(place).id()).collect();
    let first = copies[1].id();
    assert_eq!(numbers, [first, first + 1, first + 2, first + 3, first + 4]);
    copies[1].nth(3).set_text("2");
    copies[2].nth(1).remove();
    app.settle();
    let expected = ["one", "two", "three", "one", "2", "three", "two", "three"];
    assert_eq!(app.read(), expected);
    copies[1].nth(2).set_background(RED);
    copies[1].nth(2).append(Node::new(text("more")));
    copies[0].remove();
    app.settle();
    assert_eq!(app.read(), ["one", "2", "more", "three", "two", "three"]);
    assert!(!copies[0].nth(4).is_alive() && !copies[2].nth(1).is_alive());
}

#[test]
fn copies_take_the_places_of_those_that_left() {
    let (mut app, all) = screen();
    let sizes = [3, 8, 5].map(|count| {
        let lines = (0..count).map(|_| row().child(text("a line")));
        Template::new(column().children(lines))
    });
    let mut there: Vec<Node> = Vec::new();
    let mut most = 0;
    for round in 0..600 {
        let one = if round % 4 == 0 {
            Node::new(row().size(2.0, 2.0))
        } else {
            sizes[round % 3].copy()
        };
        all.append(one);
        there.push(one);
        if there.len() > 40 {
            there.remove(round * 7 % 40).remove();
        }
        app.settle();
        let slots = memory_use(app.scene()).nodes;
        most = if round < 100 { slots } else { most };
        assert!(slots <= 2 * most, "{slots} slots in round {round}");
    }
}

#[test]
fn a_copy_has_letters_as_large_as_the_user_asks_by_then() {
    let (mut app, all) = screen();
    let template = Template::new(row().child(text("a crab").font_size(20.0)));
    let height = |app: &mut Headless| {
        let holder = Node::new(row());
        let copy = template.copy();
        holder.append(copy);
        all.append(holder);
        app.settle();
        copy.nth(1).frame().expect("it is there").h
    };
    let before = height(&mut app);
    environment::set_text_scale(2.0);
    let (after, described) = (height(&mut app), Node::new(text("a crab").font_size(20.0)));
    all.append(described);
    app.settle();
    assert!(after > 1.5 * before);
    assert_eq!(described.frame().expect("it is there").h, after);
    environment::set_text_scale(1.0);
}

#[test]
fn copies_spring_to_where_layout_puts_them() {
    let (mut app, list) = screen();
    let line = row().height(50.0).animate_layout(Spring::default());
    let mold = Template::new(line);
    let [one, other] = [mold.copy(), mold.copy()];
    list.append(one);
    list.append(other);
    app.settle();
    let top = |node: Node| node.frame().expect("it is there").y;
    assert_eq!(top(other), 50.0);
    one.set_layout(|it| it.height(150.0));
    app.advance(0.05);
    assert!(top(other) > 51.0 && top(other) < 149.0, "on its way");
    app.settle();
    assert_eq!(top(other), 150.0);
}

#[test]
#[should_panic(expected = "what reads signals in a template")]
fn what_reads_signals_is_not_copied() {
    let width = signal(3.0);
    Template::new(row().child(row().width(width)));
}

#[test]
#[should_panic(expected = "what hears gestures in a template")]
fn what_hears_taps_is_not_copied() {
    Template::new(row().child(text("a button").on_tap(|| {})));
}

#[test]
#[should_panic(expected = "a mask in a template")]
fn a_mask_is_not_copied() {
    Template::new(row().child(column().mask(row())));
}

#[test]
#[should_panic(expected = "in a template: describe it again in its copies")]
fn a_list_is_not_copied() {
    Template::new(row().child(list(3, 10.0, |_| row())));
}

#[test]
fn a_template_leaves_nothing_in_the_tree() {
    let (mut app, _) = screen();
    let before = crate::host::memory::nodes_in_use();
    let template = Template::new(card("Ana"));
    let _waits = template.copy();
    drop(template);
    app.settle();
    assert_eq!(
        crate::host::memory::nodes_in_use(),
        before + 7,
        "the copy waits"
    );
}

#[test]
#[ignore = "prints timings: cargo test --release -p aratu-ui time_copies -- --ignored --nocapture"]
fn time_copies() {
    let line = || {
        let words = column().grow(1.0).gap(2.0).child(text("")).child(text(""));
        row()
            .height(44.0)
            .gap(12.0)
            .padding(4.0)
            .background(RED)
            .child(column().size(36.0, 36.0).radius(18.0).background(BLUE))
            .child(words)
            .child(text(""))
            .child(column().height(1.0).background(GREEN))
    };
    let (_app, all) = screen();
    let template = Template::new(line());
    let make = |make: &dyn Fn() -> Node| {
        let mut times: Vec<f64> = (0..41)
            .map(|_| {
                let holder = Node::new(column());
                let start = Instant::now();
                (0..1_000).for_each(|_| holder.append(make()));
                let time = start.elapsed().as_secs_f64() * 1e3;
                holder.remove();
                time
            })
            .collect();
        times.sort_by(f64::total_cmp);
        times[times.len() / 2]
    };
    println!(
        "1,000 rows of 7, with no words: described {:.3} ms",
        make(&|| Node::new(line()))
    );
    println!(
        "1,000 rows of 7, with no words: copied {:.3} ms",
        make(&|| template.copy())
    );
    assert!(all.is_alive() && testing::view().2 > 0.0);
    let mut scene = Scene::new();
    flush::flush(&mut scene, VIEW.0, VIEW.1, 1.0);
}
