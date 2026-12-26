use crate::host::testing;
use aratu_scene::{Rect, Scene};

use crate::host::{access, flush, gestures, scrolling};
use crate::{Element, Rgba, column, mount, row, scroll, show, signal, text};

const RED: Rgba = Rgba::rgb(255, 0, 0);
const GREEN: Rgba = Rgba::rgb(0, 255, 0);
const BLUE: Rgba = Rgba::rgb(0, 0, 255);

fn fill_at(scene: &Scene, x: f32, y: f32) -> Option<Rgba> {
    let hit = scene.hit_test(x, y)?;
    scene[hit.layer]
        .quads
        .style(hit.quad)
        .map(|style| style.fill)
}

#[test]
fn an_absolute_element_covers_what_comes_after_it_in_the_flow() {
    let mut scene = Scene::new();
    let badge = row()
        .absolute()
        .top(30.0)
        .left(0.0)
        .size(20.0, 20.0)
        .background(BLUE);
    let root = column()
        .fill()
        .child(row().size(100.0, 40.0).background(RED).child(badge))
        .child(row().size(100.0, 40.0).background(GREEN));

    mount(&mut scene, root, 200.0, 200.0, 1.0);

    assert_eq!(fill_at(&scene, 5.0, 45.0), Some(BLUE), "over the next row");
    assert_eq!(fill_at(&scene, 50.0, 45.0), Some(GREEN));
    assert_eq!(fill_at(&scene, 50.0, 5.0), Some(RED));
}

fn cover() -> Element {
    row().absolute().inset(0.0).background(BLUE)
}

fn relative_card() -> Element {
    row().size(100.0, 40.0).background(RED).relative()
}

#[test]
fn a_relative_element_covers_the_absolute_ones_before_it() {
    let shows = |children: Vec<Element>| {
        let mut scene = Scene::new();
        let root = column().fill().children(children);
        mount(&mut scene, root, 200.0, 200.0, 1.0);
        fill_at(&scene, 50.0, 20.0)
    };
    let in_flow = || row().size(100.0, 40.0).background(RED);
    assert_eq!(shows(vec![cover(), relative_card()]), Some(RED));
    assert_eq!(shows(vec![cover(), in_flow()]), Some(BLUE));
    assert_eq!(shows(vec![relative_card(), cover()]), Some(BLUE));
    let shown = show(|| true, relative_card);
    assert_eq!(shows(vec![cover(), shown]), Some(RED), "where `show` is");
}

#[test]
fn the_relative_rows_of_a_list_are_painted_in_its_order() {
    let (mut scene, order) = (Scene::new(), signal(vec![0, 1]));
    let row_of = |id| if id == 0 { cover() } else { relative_card() };
    let root = column().fill().each(move || order.get(), |id| *id, row_of);
    mount(&mut scene, root, 200.0, 200.0, 1.0);
    let mut on_top = |ids: Vec<u8>| {
        order.set(ids);
        flush::flush(&mut scene, 200.0, 200.0, 1.0);
        fill_at(&scene, 50.0, 20.0)
    };
    assert_eq!(on_top(vec![0, 1]), Some(RED));
    assert_eq!(on_top(vec![1, 0]), Some(BLUE));
    assert_eq!(on_top(vec![0, 1]), Some(RED));
    assert_eq!(on_top(vec![1]), Some(RED));
    assert_eq!(on_top(vec![0, 2, 1]), Some(RED));
}

#[test]
fn what_is_relative_takes_no_layer_with_nothing_before_that_may_cover_it() {
    let layers = |first: Element| {
        let mut scene = Scene::new();
        let rows = (0..100).map(|_| relative_card());
        let root = column().fill().child(first).children(rows);
        mount(&mut scene, root, 200.0, 5_000.0, 1.0);
        scene.order().len()
    };
    assert_eq!(layers(relative_card()), 1);
    assert_eq!(
        layers(cover()),
        3,
        "that of the screen, the cover, the rows"
    );
}

#[test]
fn absolute_elements_in_one_pane_share_one_layer() {
    let mut scene = Scene::new();
    let rows = (0..100).map(|_| {
        row()
            .size(100.0, 10.0)
            .background(RED)
            .child(row().absolute().inset(2.0).background(BLUE))
    });

    mount(
        &mut scene,
        column().fill().children(rows),
        200.0,
        2000.0,
        1.0,
    );

    assert_eq!(scene.order().len(), 2, "the screen's layer and its overlay");
    assert_eq!(fill_at(&scene, 50.0, 995.0), Some(BLUE));
}

#[test]
fn insets_place_an_absolute_element_inside_its_parent() {
    let mut scene = Scene::new();
    let card = row().size(100.0, 100.0).background(RED).child(
        row()
            .absolute()
            .top(5.0)
            .right(5.0)
            .size(20.0, 20.0)
            .background(BLUE),
    );

    mount(
        &mut scene,
        column().fill().padding(10.0).child(card),
        200.0,
        200.0,
        1.0,
    );

    let hit = scene.hit_test(90.0, 20.0).expect("the badge");
    assert_eq!(
        scene[hit.layer].quads.rect(hit.quad),
        Some(Rect::new(85.0, 15.0, 20.0, 20.0))
    );
}

#[test]
fn an_absolute_element_scrolls_with_its_scroll_element() {
    let mut scene = Scene::new();
    let position = signal(0.0);
    let content = scroll()
        .fill()
        .position(position)
        .child(row().size(100.0, 400.0).background(RED))
        .child(row().absolute().top(0.0).size(20.0, 20.0).background(BLUE));
    mount(&mut scene, content, 100.0, 100.0, 1.0);

    position.set(50.0);
    flush::flush(&mut scene, 100.0, 100.0, 1.0);

    let offsets: Vec<[f32; 2]> = scene
        .order()
        .iter()
        .map(|layer| scene[*layer].offset())
        .filter(|offset| *offset != [0.0, 0.0])
        .collect();
    assert_eq!(offsets, [[0.0, -50.0], [0.0, -50.0]], "content and overlay");
    assert_eq!(fill_at(&scene, 5.0, 5.0), Some(RED), "the badge went up");
}

#[test]
fn a_tap_on_an_absolute_element_reaches_it_and_not_what_is_below() {
    let mut scene = Scene::new();
    let below = signal(0);
    let above = signal(0);
    let root = column().fill().child(
        row()
            .size(100.0, 100.0)
            .background(RED)
            .on_tap(move || below.update(|taps| *taps += 1))
            .child(
                row()
                    .absolute()
                    .inset(25.0)
                    .background(BLUE)
                    .on_tap(move || above.update(|taps| *taps += 1)),
            ),
    );
    mount(&mut scene, root, 200.0, 200.0, 1.0);

    let node = gestures::handlers::tappable_at(&scene, 50.0, 50.0).expect("something to tap");
    gestures::handlers::tap(node);

    assert_eq!((above.get(), below.get()), (1, 0));
}

fn list_of_rows() -> crate::Element {
    let rows = (0..20).map(|_| row().size(200.0, 40.0).background(RED));
    scroll().fill().gap(10.0).children(rows)
}

fn scrolled_by(scene: &mut Scene, x: f32, y: f32) -> f32 {
    let before: Vec<f32> = scene.layers().iter().map(|l| l.offset()[1]).collect();
    testing::pointer_down(scene, x, y, true, 0.0);
    testing::pointer_move(x, y - 20.0, 0.01);
    testing::pointer_move(x, y - 30.0, 0.02);
    testing::pointer_up(scene, x, y - 30.0, 0.5);
    flush::flush(scene, 200.0, 200.0, 1.0);
    let after = scene.layers().iter().map(|l| l.offset()[1]);
    before.iter().zip(after).map(|(b, a)| b - a).sum()
}

#[test]
fn what_covers_a_scroll_element_keeps_its_content_still() {
    let mut scene = Scene::new();
    let modal = column()
        .absolute()
        .top(100.0)
        .left(0.0)
        .size(200.0, 100.0)
        .background(BLUE);
    let page = column().fill().child(list_of_rows()).child(modal);
    mount(&mut scene, page, 200.0, 200.0, 1.0);

    assert_eq!(scrolled_by(&mut scene, 50.0, 150.0), 0.0, "on the modal");
    assert!(
        !scrolling::scroll_at(&scene, 50.0, 150.0, 0.0, 30.0),
        "a wheel"
    );
    assert_eq!(scrolled_by(&mut scene, 50.0, 80.0), 10.0, "above it");
}

#[test]
fn a_gap_between_rows_scrolls_like_the_rows() {
    let mut scene = Scene::new();
    let page = column().fill().background(GREEN).child(list_of_rows());
    mount(&mut scene, page, 200.0, 200.0, 1.0);
    assert_eq!(fill_at(&scene, 50.0, 45.0), Some(GREEN));

    assert_eq!(scrolled_by(&mut scene, 50.0, 45.0), 10.0);
}

#[test]
fn what_faded_out_is_neither_touched_nor_read() {
    let opacity = signal(1.0_f32);
    let taps = signal(0);
    let mut scene = Scene::new();
    let page = column().fill().opacity(move || opacity.get()).child(
        row()
            .size(100.0, 40.0)
            .on_tap(move || taps.update(|taps| *taps += 1))
            .child(crate::text("Send")),
    );
    mount(&mut scene, column().fill().child(page), 200.0, 200.0, 1.0);
    assert_eq!(access::elements().len(), 1);

    opacity.set(0.0);
    flush::flush(&mut scene, 200.0, 200.0, 1.0);
    testing::pointer_down(&mut scene, 50.0, 20.0, true, 0.0);
    testing::pointer_up(&scene, 50.0, 20.0, 0.1);

    assert_eq!(taps.get(), 0);
    assert!(access::elements().is_empty());
}

#[test]
fn a_slide_moves_an_element_by_its_own_size() {
    let away = signal(0.0_f32);
    let width = signal(100.0_f32);
    let mut scene = Scene::new();
    let page = row()
        .size(100.0, 40.0)
        .width(move || width.get())
        .background(BLUE)
        .slide(move || [away.get(), 0.0]);
    mount(&mut scene, column().fill().child(page), 200.0, 200.0, 1.0);
    let at = |scene: &Scene| scene.layers()[1].offset()[0];
    assert_eq!(at(&scene), 0.0);

    away.set(0.5);
    flush::flush(&mut scene, 200.0, 200.0, 1.0);
    assert_eq!(at(&scene), 50.0);
    assert!(scene.layers()[1].transform().is_identity());

    width.set(60.0);
    flush::flush(&mut scene, 200.0, 200.0, 1.0);
    assert_eq!(at(&scene), 30.0, "half of the new width");
}

#[test]
fn what_comes_and_goes_after_an_element_with_a_layer_leaves_none_behind() {
    let shown = signal(0_u32);
    let item = |_| {
        row()
            .child(row().size(10.0, 10.0).background(RED).opacity(0.5))
            .child(row().size(10.0, 10.0).background(GREEN))
            .child(text("beside"))
    };
    let root = column().child(column().each(move || vec![shown.get()], |id| *id, item));
    let mut scene = Scene::new();
    mount(&mut scene, root, 200.0, 200.0, 1.0);
    let layers = scene.order().len();
    for next in 1..100 {
        shown.set(next);
        flush::flush(&mut scene, 200.0, 200.0, 1.0);
        assert_eq!(fill_at(&scene, 15.0, 5.0), Some(GREEN));
    }
    let now = scene.order().len();
    assert!(now <= layers + 1, "{now} layers from {layers}");
}
