use std::time::{Duration, Instant};

use aratu_scene::{NativeViewFrame, Rect, Scene};
use aratu_shell::Insets;

use crate::clock;
use crate::host::wishes::take_requests;
use crate::host::{baking, environment, flush, native_views, testing};
use crate::{
    Element, NativeView, Node, PanAxis, Rgba, Shadow, column, mount, native, row, scroll, show,
    signal, text,
};

const WHITE: Rgba = Rgba::rgb(255, 255, 255);

fn view() -> Element {
    native(NativeView::default())
}

fn flush(scene: &mut Scene) {
    flush::flush(scene, 200.0, 200.0, 1.0);
}

fn open(root: Element) -> Scene {
    let mut scene = Scene::new();
    mount(&mut scene, root, 200.0, 200.0, 1.0);
    scene
}

fn shown_views(scene: &Scene) -> Vec<(NativeViewFrame, [f32; 2])> {
    let layers = scene.order().iter().map(|id| &scene[*id]);
    let shown = layers.filter_map(|layer| {
        let (view, [x, y]) = (layer.native_view()?, layer.offset());
        Some((view, [view.rect.x + x, view.rect.y + y]))
    });
    shown.collect()
}

fn directions_around(view: u32) -> Vec<&'static str> {
    let directions = [
        ("left", [-10.0, 0.0]),
        ("right", [10.0, 0.0]),
        ("up", [0.0, -10.0]),
        ("down", [0.0, 10.0]),
    ];
    let taken = directions
        .into_iter()
        .filter_map(|(name, travel)| native_views::can_drag_around(view, travel).then_some(name));
    taken.collect()
}

fn view_changes() -> (Vec<u32>, Vec<u32>) {
    let (added, removed): (Vec<_>, Vec<_>) =
        (take_requests().native_views.into_iter()).partition(|(_, view)| view.is_some());
    let numbers = |views: Vec<(u32, _)>| views.into_iter().map(|(number, _)| number).collect();
    (numbers(added), numbers(removed))
}

#[test]
fn a_view_has_the_box_of_its_element_without_the_padding() {
    let framed = view().size(100.0, 60.0).padding(10.0).radius(8.0);
    let scene = open(column().child(row().height(20.0)).child(framed));
    let [(view, _)] = shown_views(&scene)[..] else {
        panic!("one native view");
    };
    assert_eq!(view.rect, Rect::new(10.0, 30.0, 80.0, 40.0));
    assert_eq!(view.style.radii().alike(), Some(8.0));
    assert_eq!(view_changes(), (vec![view.number], vec![]));
    assert_eq!(view_changes(), (vec![], vec![]), "reported once");
}

#[test]
fn a_view_comes_and_leaves_with_its_element_and_its_number_is_given_again() {
    let shown = signal(true);
    let root = column()
        .child(view().size(50.0, 10.0))
        .child(show(move || shown.get(), || view().size(50.0, 10.0)));
    let mut scene = open(root);
    assert_eq!(view_changes(), (vec![0, 1], vec![]));
    for _ in 0..3 {
        shown.set(false);
        flush(&mut scene);
        assert_eq!(view_changes(), (vec![], vec![1]));
        assert_eq!(shown_views(&scene).len(), 1);
        shown.set(true);
        flush(&mut scene);
        assert_eq!(view_changes(), (vec![1], vec![]));
        assert_eq!(shown_views(&scene).len(), 2);
    }
}

#[test]
fn what_is_painted_after_a_view_goes_over_it_and_takes_its_touches() {
    let badge = row()
        .absolute()
        .top(10.0)
        .left(10.0)
        .size(20.0, 20.0)
        .background(WHITE);
    let root = column().fill().background(WHITE).child(
        row()
            .child(view().size(100.0, 100.0))
            .child(row().size(50.0, 50.0).background(WHITE))
            .child(badge),
    );
    let scene = open(root);
    let at = |x, y| native_views::native_view_at(&scene, x, y);
    assert_eq!(at(50.0, 40.0), Some((0, [50.0, 40.0])));
    assert_eq!(at(15.0, 15.0), None, "under the badge");
    assert_eq!(at(120.0, 20.0), None, "beside it");
    let holds = |id: &&aratu_scene::LayerId| scene[**id].native_view().is_some();
    let depth = scene.order().iter().position(|id| holds(&id));
    let depth = depth.expect("its layer");
    let over = &scene.order()[depth + 1..];
    let boxes: usize = over.iter().map(|id| scene[*id].quads.len()).sum();
    assert_eq!(boxes, 2, "the box after it and the badge");
}

#[test]
fn a_view_stays_over_the_boxes_that_it_and_what_it_is_in_get_later() {
    let own = || view().size(50.0, 40.0);
    let (holder, held) = (Node::new(column().size(150.0, 100.0)), Node::new(own()));
    holder.append(held);
    let mut scene = open(column().fill().node(holder));
    let mut boxes_under = || {
        flush(&mut scene);
        let mut layers = scene.order().iter().map(|id| &scene[*id]);
        let with_view = layers.find_map(|layer| Some((layer, layer.native_view()?.slot)));
        let (layer, slot) = with_view.expect("its layer");
        let boxes = layer.quads.styles().iter().zip(0..);
        let seen = boxes.filter(|(style, _)| style.fill.0[3] > 0);
        let places: Vec<u32> = seen.map(|(_, place)| place).collect();
        assert!(
            places.iter().all(|place| *place < slot),
            "{places:?} {slot}"
        );
        places.len()
    };
    assert_eq!(boxes_under(), 0);
    holder.set_background(WHITE);
    assert_eq!(boxes_under(), 1);
    held.set_background(WHITE);
    assert_eq!(boxes_under(), 2);
    let shadow = Shadow {
        color: WHITE,
        blur: 4.0,
        offset: [0.0, 2.0],
        spread: 0.0,
    };
    held.describe(own().background(WHITE).shadow(shadow));
    assert_eq!(boxes_under(), 3);
}

#[test]
fn a_view_scrolls_and_is_cut_with_what_it_is_in() {
    let position = signal(0.0);
    let root = column().child(
        scroll()
            .position(position)
            .size(200.0, 100.0)
            .child(row().height(60.0))
            .child(view().size(80.0, 80.0))
            .child(row().height(400.0)),
    );
    let mut scene = open(root);
    assert_eq!(shown_views(&scene)[0].1, [0.0, 60.0]);
    assert_eq!(
        native_views::native_view_at(&scene, 20.0, 90.0),
        Some((0, [20.0, 30.0])),
        "in sight"
    );
    assert_eq!(
        native_views::native_view_at(&scene, 20.0, 110.0),
        None,
        "cut"
    );

    position.set(40.0);
    flush(&mut scene);
    assert_eq!(shown_views(&scene)[0].1, [0.0, 20.0]);
    assert_eq!(
        native_views::native_view_at(&scene, 20.0, 90.0),
        Some((0, [20.0, 70.0]))
    );
    let id = scene
        .order()
        .iter()
        .find(|id| scene[**id].native_view().is_some());
    let clip = scene[*id.expect("its layer")].placement().clip_rect();
    assert_eq!(clip, Some(Rect::new(0.0, 0.0, 200.0, 100.0)));
}

#[test]
fn a_touch_on_content_that_goes_on_by_itself_stops_it() {
    let position = signal(0.0);
    let views = (0..30).map(|_| view().size(200.0, 50.0));
    let root = scroll().position(position).fill().children(views);
    let mut scene = open(root);
    assert!(native_views::native_view_at(&scene, 50.0, 50.0).is_some());
    crate::fling(position, 1_000.0);
    assert!(testing::coast(0.016));
    flush(&mut scene);
    assert_eq!(native_views::native_view_at(&scene, 50.0, 50.0), None);
    testing::press(&mut scene, 50.0, 50.0);
    flush(&mut scene);
    assert!(
        native_views::native_view_at(&scene, 50.0, 50.0).is_some(),
        "at rest"
    );
}

#[test]
fn a_view_is_reached_again_once_it_has_glided_to_a_stop() {
    let position = signal(0.0);
    let views = (0..30).map(|_| view().size(200.0, 50.0));
    let mut scene = open(scroll().position(position).fill().children(views));
    crate::fling(position, 1_000.0);
    let long_ago = Instant::now().checked_sub(Duration::from_secs(10));
    clock::set_override(long_ago);
    assert!(baking::bake(&mut scene));
    assert_eq!(native_views::native_view_at(&scene, 50.0, 50.0), None);
    clock::set_override(None);
    assert!(native_views::native_view_at(&scene, 50.0, 50.0).is_some());
    assert!(!native_views::native_view_hit_areas(&scene).is_empty());
}

#[test]
fn views_that_come_and_go_leave_no_layer_behind() {
    let rows = signal(vec![0_u32]);
    let root = column().children([crate::element::column().each_value(
        move || rows.get(),
        |_| {
            row()
                .height(10.0)
                .child(view().size(20.0, 10.0))
                .child(text("beside"))
        },
    )]);
    let mut scene = open(root);
    let layers = scene.order().len();
    for round in 1..200 {
        rows.set(vec![round]);
        flush(&mut scene);
    }
    assert_eq!(shown_views(&scene).len(), 1);
    assert!(
        scene.order().len() <= layers + 2,
        "{} layers from {layers}",
        scene.order().len()
    );
}

#[test]
fn a_view_is_reached_around_what_is_over_it_and_not_while_it_goes() {
    let (position, sheet) = (signal(0.0), signal(false));
    let page = scroll()
        .position(position)
        .fill()
        .child(view().size(200.0, 150.0))
        .child(row().height(400.0));
    let over = move || {
        let paper = row().absolute().left(0.0).right(0.0).bottom(0.0);
        paper.height(80.0).background(WHITE)
    };
    let sheet_over = show(move || sheet.get(), over).absolute().inset(0.0);
    let mut scene = open(column().fill().child(page).child(sheet_over));
    let reach = |scene: &Scene| {
        native_views::native_view_hit_areas(scene)
            .pop()
            .map(|(_, reach)| reach)
    };

    let whole = reach(&scene).expect("nothing over it");
    assert_eq!(whole.rect, Rect::new(0.0, 0.0, 200.0, 150.0));
    assert!(whole.excluded.is_empty());
    sheet.set(true);
    flush(&mut scene);
    let part = reach(&scene).expect("above the sheet");
    assert_eq!(part.excluded, [Rect::new(0.0, 120.0, 200.0, 30.0)]);
    for y in [10.0, 119.0, 121.0, 149.0] {
        let hits = native_views::native_view_at(&scene, 50.0, y).is_some();
        assert_eq!(part.contains(50.0, y), hits, "at {y}");
    }

    crate::fling(position, 1_000.0);
    assert!(testing::coast(0.016));
    flush(&mut scene);
    assert_eq!(reach(&scene), None, "a touch would stop it");
}

#[test]
fn the_color_under_a_view_is_that_of_the_boxes_that_it_is_in() {
    let (red, veil) = (Rgba::rgb(255, 0, 0), Rgba::new(0, 0, 0, 51));
    let card = signal(red);
    let views = [view().background(veil), view()].map(|view| view.size(50.0, 20.0));
    let inside = column().background(move || card.get()).children(views);
    let root = column().child(inside).child(view().size(50.0, 20.0));
    let mut scene = open(root);
    let colors = || [0, 1, 2].map(native_views::color_under);
    let veiled = Rgba::rgb(204, 0, 0);
    assert_eq!(colors(), [veiled, red, Rgba::TRANSPARENT]);

    card.set(WHITE);
    flush(&mut scene);
    assert_eq!(colors()[1], WHITE);
}

#[test]
fn a_view_is_told_the_drags_that_move_what_is_around_it() {
    let height = signal(50.0);
    let list = scroll()
        .size(200.0, 100.0)
        .child(view().size(50.0, 20.0))
        .child(row().height(height));
    let swiped = row().on_pan(PanAxis::Horizontal, |_| {});
    let map = view().size(50.0, 20.0).contain_drags();
    let root = column()
        .child(list)
        .child(swiped.child(view().size(50.0, 20.0)))
        .child(view().size(50.0, 20.0))
        .child(row().on_pan(PanAxis::Any, |_| {}).child(map));
    let mut scene = open(root);
    assert_eq!(directions_around(0), [""; 0], "the list is short");
    assert_eq!(directions_around(1), ["left", "right"]);
    assert_eq!(directions_around(2), [""; 0], "nothing around it moves");
    assert_eq!(directions_around(3), [""; 0], "it keeps them");
    assert_eq!(directions_around(9), [""; 0], "there is no such view");

    height.set(500.0);
    flush(&mut scene);
    assert_eq!(directions_around(0), ["up", "down"]);
}

const KEYBOARD: u8 = 80;

fn cover_with_keyboard(scene: &mut Scene, height: f32) {
    environment::set_safe_area(Insets {
        bottom: height,
        ..Insets::default()
    });
    flush(scene);
}

fn page_around(height: f32) -> Scene {
    let room = || column().shrink(0.0).height(120.0);
    let view = view().shrink(0.0).size(120.0, height + 20.0).padding(10.0);
    open(scroll().fill().children([room(), view, room()]))
}

fn top_of_view(scene: &Scene) -> f32 {
    shown_views(scene)[0].1[1]
}

#[test]
fn a_field_of_a_view_comes_over_the_keyboard() {
    let mut scene = page_around(60.0);
    assert_eq!(top_of_view(&scene), 130.0);
    native_views::write_in(0, [10.0, 20.0, 80.0, 30.0]);
    flush(&mut scene);
    assert_eq!(top_of_view(&scene), 130.0, "nothing covers it yet");
    for height in 0..=KEYBOARD {
        cover_with_keyboard(&mut scene, height as f32);
        let end_of_field = (200.0 - height as f32 - 8.0).min(130.0 + 50.0);
        assert_eq!(top_of_view(&scene), end_of_field - 50.0, "in each step");
    }
}

#[test]
fn a_view_that_does_not_fit_over_the_keyboard_shows_its_start() {
    let mut scene = page_around(180.0);
    native_views::write_in(0, [0.0, 0.0, 100.0, 180.0]);
    cover_with_keyboard(&mut scene, KEYBOARD.into());
    assert_eq!(top_of_view(&scene), 8.0);
}

#[test]
fn a_view_that_nobody_writes_in_stays_where_it_is() {
    let mut scene = page_around(60.0);
    cover_with_keyboard(&mut scene, KEYBOARD.into());
    assert_eq!(top_of_view(&scene), 130.0);
    native_views::write_in(7, [0.0, 0.0, 100.0, 60.0]);
    flush(&mut scene);
    assert_eq!(top_of_view(&scene), 130.0, "no view has this number");
}
