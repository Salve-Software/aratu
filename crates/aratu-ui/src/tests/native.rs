use aratu_scene::{Guest, Rect, Scene};

use crate::host::{guests, placing, testing};
use crate::{Element, NativeView, Rgba, column, mount, native, row, scroll, show, signal, text};

const WHITE: Rgba = Rgba::rgb(255, 255, 255);

fn view() -> Element {
    native(NativeView::default())
}

fn flush(scene: &mut Scene) {
    placing::flush(scene, 200.0, 200.0, 1.0);
}

fn open(root: Element) -> Scene {
    let mut scene = Scene::new();
    mount(&mut scene, root, 200.0, 200.0, 1.0);
    scene
}

/// The guests of the scene in paint order, each with where its corner is drawn.
fn guests(scene: &Scene) -> Vec<(Guest, [f32; 2])> {
    let layers = scene.order().iter().map(|id| &scene[*id]);
    let shown = layers.filter_map(|layer| {
        let (guest, [x, y]) = (layer.guest()?, layer.offset());
        Some((guest, [guest.rect.x + x, guest.rect.y + y]))
    });
    shown.collect()
}

/// The numbers of the views that came, and after them of the ones that left.
fn news() -> (Vec<u32>, Vec<u32>) {
    let (came, left): (Vec<_>, Vec<_>) =
        (guests::guest_news().into_iter()).partition(|(_, view)| view.is_some());
    let numbers = |news: Vec<(u32, _)>| news.into_iter().map(|(number, _)| number).collect();
    (numbers(came), numbers(left))
}

#[test]
fn a_view_has_the_box_of_its_element_without_the_padding() {
    let framed = view().size(100.0, 60.0).padding(10.0).radius(8.0);
    let scene = open(column().child(row().height(20.0)).child(framed));
    let [(guest, _)] = guests(&scene)[..] else {
        panic!("one guest");
    };
    assert_eq!(guest.rect, Rect::new(10.0, 30.0, 80.0, 40.0));
    assert_eq!(guest.style.corner_radius(), 8.0);
    assert_eq!(news(), (vec![guest.number], vec![]));
    assert_eq!(news(), (vec![], vec![]), "told once");
}

#[test]
fn a_view_comes_and_leaves_with_its_element_and_its_number_is_given_again() {
    let shown = signal(true);
    let root = column()
        .child(view().size(50.0, 10.0))
        .child(show(move || shown.get(), || view().size(50.0, 10.0)));
    let mut scene = open(root);
    assert_eq!(news(), (vec![0, 1], vec![]));
    for _ in 0..3 {
        shown.set(false);
        flush(&mut scene);
        assert_eq!(news(), (vec![], vec![1]));
        assert_eq!(guests(&scene).len(), 1);
        shown.set(true);
        flush(&mut scene);
        assert_eq!(news(), (vec![1], vec![]));
        assert_eq!(guests(&scene).len(), 2);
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
    let at = |x, y| guests::guest_at(&scene, x, y);
    assert_eq!(at(50.0, 40.0), Some((0, [50.0, 40.0])));
    assert_eq!(at(15.0, 15.0), None, "under the badge");
    assert_eq!(at(120.0, 20.0), None, "beside it");
    let holds = |id: &&aratu_scene::LayerId| scene[**id].guest().is_some();
    let depth = scene.order().iter().position(|id| holds(&id));
    let depth = depth.expect("its layer");
    let over = &scene.order()[depth + 1..];
    let boxes: usize = over.iter().map(|id| scene[*id].quads.len()).sum();
    assert_eq!(boxes, 2, "the box after it and the badge");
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
    assert_eq!(guests(&scene)[0].1, [0.0, 60.0]);
    assert_eq!(
        guests::guest_at(&scene, 20.0, 90.0),
        Some((0, [20.0, 30.0])),
        "in sight"
    );
    assert_eq!(guests::guest_at(&scene, 20.0, 110.0), None, "cut");

    position.set(40.0);
    flush(&mut scene);
    assert_eq!(guests(&scene)[0].1, [0.0, 20.0]);
    assert_eq!(
        guests::guest_at(&scene, 20.0, 90.0),
        Some((0, [20.0, 70.0]))
    );
    let id = scene
        .order()
        .iter()
        .find(|id| scene[**id].guest().is_some());
    let clip = scene[*id.expect("its layer")].clip();
    assert_eq!(clip, Some(Rect::new(0.0, 0.0, 200.0, 100.0)));
}

#[test]
fn a_touch_on_content_that_goes_on_by_itself_stops_it() {
    let position = signal(0.0);
    let views = (0..30).map(|_| view().size(200.0, 50.0));
    let root = scroll().position(position).fill().children(views);
    let mut scene = open(root);
    assert!(guests::guest_at(&scene, 50.0, 50.0).is_some());
    crate::fling(position, 1_000.0);
    assert!(testing::coast(0.016));
    flush(&mut scene);
    assert_eq!(guests::guest_at(&scene, 50.0, 50.0), None);
    testing::press(&mut scene, 50.0, 50.0);
    flush(&mut scene);
    assert!(guests::guest_at(&scene, 50.0, 50.0).is_some(), "at rest");
}

#[test]
fn views_that_come_and_go_leave_no_layer_behind() {
    let rows = signal(vec![0_u32]);
    let root = column().children([crate::element::column().each(
        move || rows.get(),
        |id| *id,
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
    assert_eq!(guests(&scene).len(), 1);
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
    let reach = |scene: &Scene| guests::guest_reaches(scene).pop().map(|(_, reach)| reach);

    let whole = reach(&scene).expect("nothing over it");
    assert_eq!(whole.rect, Rect::new(0.0, 0.0, 200.0, 150.0));
    assert!(whole.excluded.is_empty());
    sheet.set(true);
    flush(&mut scene);
    let part = reach(&scene).expect("above the sheet");
    assert_eq!(part.excluded, [Rect::new(0.0, 120.0, 200.0, 30.0)]);
    for y in [10.0, 119.0, 121.0, 149.0] {
        let hits = guests::guest_at(&scene, 50.0, y).is_some();
        assert_eq!(part.contains(50.0, y), hits, "at {y}");
    }

    crate::fling(position, 1_000.0);
    assert!(testing::coast(0.016));
    flush(&mut scene);
    assert_eq!(reach(&scene), None, "a touch would stop it");
}
