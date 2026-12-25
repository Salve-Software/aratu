use aratu_scene::{Layer, Rect, Rgba, Scene};
use aratu_shell::AccessAction;

use super::in_window;
use crate::host::{access, baking, flush, gestures, testing};
use crate::{column, list, mount, row, scroll, signal, text};

const RING_COLOR: Rgba = Rgba::rgb(57, 181, 0);

fn flush(scene: &mut Scene) {
    flush::flush(scene, 300.0, 400.0, 1.0);
}

fn mark(label: &str, width: f32) {
    let read = access::elements().into_iter();
    let mut named = read.filter(|one| one.label == label);
    let id = named.next_back().expect("it is read").id;
    let color = RING_COLOR;
    access::perform(id, AccessAction::SetFocusRing { color, width });
}

fn line(scene: &Scene) -> Option<(&Layer, Rect)> {
    let layer = &scene[*scene.order().last()?];
    let rect = *layer.quads.rects().first()?;
    let style = layer.quads.styles().first()?;
    let is_shown = style.border_color == RING_COLOR && rect.w > 0.0;
    is_shown.then_some((layer, in_window(layer, rect)))
}

#[test]
fn a_line_goes_around_what_is_read_and_stays_with_it() {
    let mut scene = Scene::new();
    let position = signal(0.0);
    let rows = (0..20).map(|at| text(format!("Row {at}")).height(40.0).shrink(0.0));
    let page = scroll().height(200.0).position(position).children(rows);
    let root = column()
        .fill()
        .child(row().height(50.0).shrink(0.0))
        .child(page);
    mount(&mut scene, root, 300.0, 400.0, 1.0);
    flush(&mut scene);
    let layers = scene.layers().len();
    assert!(line(&scene).is_none());

    mark("Row 2", 3.0);
    flush(&mut scene);
    let (layer, rect) = line(&scene).expect("a line");
    assert_eq!((rect.y, rect.h), (130.0, 40.0));
    let shown = Rect::new(0.0, 50.0, 300.0, 200.0);
    let clip = layer.placement().clip_rect();
    assert_eq!(clip, Some(shown), "cut with the page");

    position.set(60.0);
    flush(&mut scene);
    let place = |scene: &Scene| line(scene).map(|(_, rect)| rect.y);
    assert_eq!(place(&scene), Some(70.0), "it scrolls with its element");
    mark("Row 3", 3.0);
    flush(&mut scene);
    assert_eq!(place(&scene), Some(110.0));
    assert_eq!(scene.layers().len(), layers + 1, "one line, that moves");

    mark("Row 3", 0.0);
    flush(&mut scene);
    assert!(line(&scene).is_none());
}

#[test]
fn a_line_is_told_the_way_of_a_list_that_glides() {
    let mut scene = Scene::new();
    let rows = list(200, 40.0, |index| {
        text(move || format!("Row {}", index.get()))
    });
    mount(
        &mut scene,
        column().fill().child(rows.fill()),
        300.0,
        400.0,
        1.0,
    );
    flush(&mut scene);
    mark("Row 8", 3.0);
    flush(&mut scene);

    testing::drag_begin(&scene, 150.0, 300.0, 0.0);
    for step in 1..=5 {
        let part = step as f32 / 5.0;
        testing::drag_move(150.0, 300.0 - 200.0 * part, 0.01 * f64::from(step));
        flush(&mut scene);
    }
    assert!(testing::drag_end(0.05), "it coasts");
    flush(&mut scene);
    assert!(baking::bake(&mut scene), "the whole animation is baked");

    let of_list = scene.layers().first().and_then(|layer| layer.track());
    let (layer, _) = line(&scene).expect("a line");
    let on_way = |layer: &Layer| layer.track().map(|track| track.places().len());
    let last = scene.order().last().expect("a layer").index();
    let paths: Vec<_> = scene.layers().iter().filter_map(on_way).collect();
    let line_path = on_way(layer).expect("it glides too");
    assert!(paths.iter().filter(|path| **path == line_path).count() > 1);
    assert!(of_list.is_none(), "the screen itself stays");

    let track_changed = |scene: &mut Scene| scene.layers_mut()[last].take_track_change();
    assert!(track_changed(&mut scene));
    flush(&mut scene);
    assert!(!track_changed(&mut scene), "reported once");
}

#[test]
fn a_line_is_around_an_element_where_it_moved_to() {
    let mut scene = Scene::new();
    let moved = text("Moved").height(30.0).offset([40.0, 25.0]);
    mount(&mut scene, column().fill().child(moved), 300.0, 400.0, 1.0);
    flush(&mut scene);
    mark("Moved", 2.0);
    flush(&mut scene);
    let (_, rect) = line(&scene).expect("a line");
    assert_eq!([rect.x, rect.y], [40.0, 25.0]);
}

#[test]
fn a_finger_reaches_what_is_under_the_line() {
    let mut scene = Scene::new();
    let taps = signal(0);
    let button = row()
        .size(100.0, 40.0)
        .on_tap(move || taps.update(|taps| *taps += 1))
        .child(text("Press"));
    mount(&mut scene, column().fill().child(button), 300.0, 400.0, 1.0);
    flush(&mut scene);
    mark("Press", 4.0);
    flush(&mut scene);
    gestures::handlers::tap(gestures::handlers::tappable_at(&scene, 1.0, 1.0).expect("the button"));
    assert_eq!(taps.get(), 1);
}

#[test]
fn the_line_goes_when_its_element_does() {
    let mut scene = Scene::new();
    let shown = signal(true);
    let root = column()
        .fill()
        .child(crate::show(
            move || shown.get(),
            || text("Going").height(30.0),
        ))
        .child(text("Staying"));
    mount(&mut scene, root, 300.0, 400.0, 1.0);
    flush(&mut scene);
    mark("Going", 2.0);
    flush(&mut scene);
    assert!(line(&scene).is_some());

    shown.set(false);
    flush(&mut scene);
    assert!(line(&scene).is_none());
}
