use crate::host::testing;
use aratu_scene::Scene;
use aratu_shell::AccessAction;

use crate::host::{access, baking, flush, gestures, scrolling, text_input};
use crate::{
    Element, Headless, Rgba, Spring, Transition, animation, batch, column, mount, on_cleanup, row,
    scroll, show, signal, text, text_input,
};

const NOTE: Rgba = Rgba::rgb(255, 0, 0);
const REST: Rgba = Rgba::rgb(0, 0, 255);

fn flush(scene: &mut Scene) {
    flush::flush(scene, 300.0, 400.0, 1.0);
}

fn open(root: Element) -> Scene {
    let mut scene = Scene::new();
    mount(&mut scene, root, 300.0, 400.0, 1.0);
    flush(&mut scene);
    scene
}

fn pass(scene: &mut Scene, seconds: f32) {
    animation::advance(seconds);
    flush(scene);
}

fn drawn(scene: &Scene, color: Rgba) -> Vec<(f32, f32)> {
    let mut drawn = Vec::new();
    for layer in scene.layers() {
        let place = layer.placement();
        for (rect, style) in layer.quads.rects().iter().zip(layer.quads.styles()) {
            if style.fill == color && rect.w > 0.0 {
                drawn.push((rect.y + place.offset[1], place.opacity));
            }
        }
    }
    drawn.sort_by(|a, b| a.0.total_cmp(&b.0));
    drawn
}

fn note() -> Element {
    row().height(50.0).shrink(0.0).background(NOTE)
}

fn rest() -> Element {
    row().height(30.0).shrink(0.0).background(REST)
}

#[test]
fn content_that_springs_to_its_place_leaves_from_where_it_is() {
    let shown = signal(true);
    let content = || {
        let note = row().size(40.0, 20.0).background(NOTE);
        note.transition(Transition::fade())
            .animate_layout(Spring::default())
    };
    let root = column()
        .fill()
        .child(row().height(60.0).shrink(0.0))
        .child(show(move || shown.get(), content));
    let mut scene = open(root);
    shown.set(false);
    flush(&mut scene);
    for _ in 0..3 {
        assert_eq!(drawn(&scene, NOTE)[0].0, 60.0);
        pass(&mut scene, 0.02);
    }
}

#[test]
fn content_comes_from_away_and_leaves_there() {
    let shown = signal(false);
    let rise = Transition::fade().offset([0.0, 20.0]);
    let root = column()
        .fill()
        .child(show(move || shown.get(), move || note().transition(rise)))
        .child(rest());
    let mut scene = open(root);
    assert_eq!(drawn(&scene, NOTE), []);

    shown.set(true);
    flush(&mut scene);
    assert_eq!(drawn(&scene, NOTE), [(20.0, 0.0)], "away to begin with");
    assert_eq!(
        drawn(&scene, REST),
        [(50.0, 1.0)],
        "it has its room at once"
    );
    pass(&mut scene, 0.1);
    let (down, seen) = drawn(&scene, NOTE)[0];
    assert!(down > 0.0 && down < 20.0 && seen > 0.0 && seen < 1.0);
    pass(&mut scene, 5.0);
    assert_eq!(drawn(&scene, NOTE), [(0.0, 1.0)]);

    shown.set(false);
    flush(&mut scene);
    assert_eq!(drawn(&scene, NOTE), [(0.0, 1.0)], "it is still there");
    assert_eq!(drawn(&scene, REST), [(0.0, 1.0)], "and its room is not");
    pass(&mut scene, 0.1);
    let (down, seen) = drawn(&scene, NOTE)[0];
    assert!(down > 0.0 && down < 20.0 && seen > 0.0 && seen < 1.0);
    pass(&mut scene, 5.0);
    assert_eq!(drawn(&scene, NOTE), []);
    assert!(!animation::needs_frames());
}

#[test]
fn what_is_there_from_the_start_does_not_come() {
    let fade = Transition::fade();
    let items = signal(vec![1, 2]);
    let root = column()
        .fill()
        .child(show(|| true, move || note().transition(fade)))
        .child(column().each_value(move || items.get(), move |_| rest().transition(fade)));
    let mut scene = open(root);
    assert_eq!(drawn(&scene, NOTE), [(0.0, 1.0)]);
    assert_eq!(drawn(&scene, REST), [(50.0, 1.0), (80.0, 1.0)]);
    assert!(!animation::needs_frames());

    items.set(vec![1, 2, 3]);
    flush(&mut scene);
    let came = [(50.0, 1.0), (80.0, 1.0), (110.0, 0.0)];
    assert_eq!(drawn(&scene, REST), came, "one that is added does");
}

#[test]
fn a_child_that_leaves_a_list_makes_room_for_the_ones_that_move_up() {
    let items = signal(vec![1, 2, 3]);
    let list = column().fill().each_value(
        move || items.get(),
        |id| {
            let tile = if id == 1 { note() } else { rest() };
            tile.animate_layout(Spring::default())
                .transition(Transition::fade())
        },
    );
    let mut scene = open(list);
    items.set(vec![3, 2]);
    flush(&mut scene);
    assert_eq!(drawn(&scene, NOTE), [(0.0, 1.0)]);
    let from = drawn(&scene, REST);
    assert_eq!(from, [(50.0, 1.0), (80.0, 1.0)], "they set off from there");
    pass(&mut scene, 5.0);
    assert_eq!(drawn(&scene, NOTE), []);
    assert_eq!(drawn(&scene, REST), [(0.0, 1.0), (30.0, 1.0)]);
}

#[test]
fn content_on_its_way_out_goes_with_its_container() {
    let shown = signal(true);
    let above = signal(10.0);
    let inner = column().shrink(0.0).child(rest()).child(show(
        move || shown.get(),
        || note().transition(Transition::fade()),
    ));
    let page = scroll()
        .fill()
        .child(row().shrink(0.0).height(move || above.get()))
        .child(inner)
        .children((0..20).map(|_| rest()));
    let mut scene = open(page);
    shown.set(false);
    flush(&mut scene);
    assert_eq!(drawn(&scene, NOTE)[0].0, 40.0);
    above.set(100.0);
    flush(&mut scene);
    assert_eq!(drawn(&scene, NOTE)[0].0, 130.0);
    scrolling::scroll_at(&scene, 150.0, 200.0, 0.0, 60.0);
    flush(&mut scene);
    assert_eq!(drawn(&scene, NOTE)[0].0, 70.0);
}

#[test]
fn content_that_leaves_and_its_container_may_go_in_the_same_frame() {
    for container_first in [false, true] {
        let (items, shown) = (signal(vec![1, 2]), signal(true));
        let badge = || note().transition(Transition::fade());
        let item = move |_| column().shrink(0.0).child(show(move || shown.get(), badge));
        let items_of = move || items.get();
        let list = column().fill().each_value(items_of, item);
        let mut scene = open(list);
        assert_eq!(drawn(&scene, NOTE).len(), 2);
        batch(|| {
            if container_first {
                items.set(vec![2]);
                shown.set(false);
            } else {
                shown.set(false);
                items.set(vec![2]);
            }
        });
        flush(&mut scene);
        pass(&mut scene, 0.02);
        assert_eq!(drawn(&scene, NOTE).len(), 1, "{container_first}");
        pass(&mut scene, 5.0);
        assert_eq!(drawn(&scene, NOTE), []);
    }
}

#[test]
fn content_on_its_way_out_is_neither_touched_nor_read() {
    let shown = signal(true);
    let taps = signal(0);
    let value = signal(String::new());
    let content = move || {
        column()
            .transition(Transition::fade())
            .child(
                row()
                    .size(100.0, 50.0)
                    .on_tap(move || taps.update(|taps| *taps += 1))
                    .child(text("Undo")),
            )
            .child(text_input(value).placeholder("Name").width(100.0))
    };
    let root = column()
        .fill()
        .child(row().size(100.0, 50.0).on_tap(move || taps.set(100)))
        .child(show(move || shown.get(), content).absolute().top(0.0));
    let mut scene = open(root);
    let [undo, field] = ["Undo", "Name"].map(|label| {
        let mut read = access::elements().into_iter();
        read.find(|one| one.label == label).expect("it is read").id
    });
    access::perform(field, AccessAction::Activate);
    text_input::type_text("a");
    assert_eq!(value.get(), "a");
    testing::pointer_down(&mut scene, 10.0, 10.0, true, 0.0);

    shown.set(false);
    flush(&mut scene);
    assert_eq!(access::elements().len(), 0);
    text_input::type_text("b");
    assert_eq!(value.get(), "a", "the focus left");
    testing::pointer_up(&scene, 10.0, 10.0, 0.1);
    access::perform(undo, AccessAction::Activate);
    assert_eq!(taps.get(), 0, "the finger and the reader were on what left");
    gestures::handlers::tap(
        gestures::handlers::tappable_at(&scene, 10.0, 10.0).expect("what is under it"),
    );
    assert_eq!(taps.get(), 100);
}

#[test]
fn what_is_under_content_that_leaves_scrolls_and_not_that() {
    let shown = signal(true);
    let (under, over) = (signal(0.0), signal(0.0));
    let rows = || (0..30).map(|_| rest().width(100.0));
    let sheet = move || {
        let sheet = scroll().size(300.0, 400.0).position(over).children(rows());
        sheet.transition(Transition::fade())
    };
    let root = column()
        .fill()
        .child(scroll().fill().position(under).children(rows()))
        .child(show(move || shown.get(), sheet).absolute().top(0.0));
    let mut scene = open(root);
    scrolling::scroll_at(&scene, 250.0, 200.0, 0.0, 30.0);
    flush(&mut scene);
    assert_eq!((under.get(), over.get()), (0.0, 30.0));
    shown.set(false);
    flush(&mut scene);
    scrolling::scroll_at(&scene, 250.0, 200.0, 0.0, 30.0);
    flush(&mut scene);
    assert_eq!((under.get(), over.get()), (30.0, 30.0));
}

#[test]
fn a_scope_lives_as_long_as_its_content_is_drawn() {
    let (shown, outer) = (signal(true), signal(true));
    let gone = signal(0);
    let content = move || {
        on_cleanup(move || gone.update(|gone| *gone += 1));
        note().transition(Transition::fade())
    };
    let inside = move || column().child(show(move || shown.get(), content));
    let mut scene = open(column().fill().child(show(move || outer.get(), inside)));
    shown.set(false);
    flush(&mut scene);
    assert_eq!(gone.get(), 0);
    pass(&mut scene, 5.0);
    assert_eq!(gone.get(), 1);

    shown.set(true);
    flush(&mut scene);
    pass(&mut scene, 5.0);
    shown.set(false);
    flush(&mut scene);
    outer.set(false);
    flush(&mut scene);
    assert_eq!(gone.get(), 2, "what it was in is gone");
    assert_eq!(drawn(&scene, NOTE), []);
}

#[test]
fn content_that_comes_back_does_not_wait_for_what_leaves() {
    let shown = signal(true);
    let content = || note().transition(Transition::fade());
    let root = column()
        .fill()
        .child(rest())
        .child(show(move || shown.get(), content));
    let mut scene = open(root);
    shown.set(false);
    flush(&mut scene);
    pass(&mut scene, 0.1);
    shown.set(true);
    flush(&mut scene);
    let both = drawn(&scene, NOTE);
    let places: Vec<_> = both.iter().map(|(down, _)| *down).collect();
    assert_eq!(places, [30.0, 30.0], "one fades out while another fades in");
    pass(&mut scene, 5.0);
    assert_eq!(drawn(&scene, NOTE), [(30.0, 1.0)]);
}

#[test]
fn content_out_of_sight_is_gone_at_once() {
    let shown = signal(true);
    let content = || note().transition(Transition::fade());
    let page = scroll()
        .fill()
        .children((0..30).map(|_| rest()))
        .child(show(move || shown.get(), content));
    let mut scene = open(page);
    shown.set(false);
    flush(&mut scene);
    assert_eq!(drawn(&scene, NOTE), []);
    assert!(!animation::needs_frames());
}

#[test]
fn a_way_in_and_a_way_out_are_told_to_the_scene_at_once() {
    let shown = signal(false);
    let pop = Transition::fade().scale(0.8);
    let content = move || note().transition(pop);
    let mut scene = open(column().fill().child(show(move || shown.get(), content)));
    for want in [true, false] {
        shown.set(want);
        flush(&mut scene);
        assert!(baking::bake(&mut scene));
        assert!(!animation::needs_frames());
        baking::unbake();
        pass(&mut scene, 5.0);
        assert_eq!(drawn(&scene, NOTE).len(), usize::from(want));
    }
}

#[test]
fn words_that_leave_a_scaled_element_are_seen_on_their_way() {
    let is_there = signal(true);
    let mut app = Headless::new(200.0, 200.0, 1.0, move || {
        let words = || text("Low tide").transition(Transition::fade());
        let shown = show(move || is_there.get(), words).scale(0.9);
        column().child(scroll().flex(1.0).child(shown))
    });
    let before = dark_pixels(&mut app);
    is_there.set(false);
    app.advance(0.02);
    let after = dark_pixels(&mut app);
    assert!(after > before / 2, "{after} of {before}");
    app.settle();
    assert_eq!(dark_pixels(&mut app), 0);
}

fn dark_pixels(app: &mut Headless) -> usize {
    let picture = app.picture();
    let pixels = picture.pixels();
    let pixels = pixels.chunks_exact(4);
    pixels.filter(|pixel| pixel[1] < 200).count()
}
