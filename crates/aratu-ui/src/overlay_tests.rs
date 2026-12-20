use aratu_scene::{Rect, Scene};

use crate::{Rgba, column, host, mount, row, scroll, signal};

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
    host::flush(&mut scene, 100.0, 100.0, 1.0);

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

    let node = host::tappable_at(&scene, 50.0, 50.0).expect("something to tap");
    host::tap(node);

    assert_eq!((above.get(), below.get()), (1, 0));
}
