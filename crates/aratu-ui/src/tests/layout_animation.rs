use aratu_scene::{Layer, Scene};

use crate::host::{baking, flush};
use crate::{
    Element, Rgba, Spring, animation, column, list, mount, row, scroll, show, signal, text,
};

const MOVED: Rgba = Rgba::rgb(255, 0, 0);
const OTHER: Rgba = Rgba::rgb(0, 0, 255);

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

fn drawn(scene: &Scene, color: Rgba) -> Vec<[f32; 2]> {
    let mut drawn = Vec::new();
    for layer in scene.layers() {
        let [x, y] = layer.offset();
        for (rect, style) in layer.quads.rects().iter().zip(layer.quads.styles()) {
            if style.fill == color && rect.w > 0.0 {
                drawn.push([rect.x + x, rect.y + y]);
            }
        }
    }
    drawn.sort_by(|a, b| a[1].total_cmp(&b[1]));
    drawn
}

fn moved(scene: &Scene) -> [f32; 2] {
    let drawn = drawn(scene, MOVED);
    assert_eq!(drawn.len(), 1, "{drawn:?}");
    drawn[0]
}

fn tile(color: Rgba) -> Element {
    row()
        .size(100.0, 40.0)
        .shrink(0.0)
        .background(color)
        .animate_layout(Spring::new(3.0, 1.0))
}

#[test]
fn an_element_springs_to_the_place_layout_gives_it() {
    let above = signal(20.0);
    let root = column()
        .fill()
        .child(row().shrink(0.0).height(move || above.get()))
        .child(tile(MOVED));
    let mut scene = open(root);
    assert_eq!(moved(&scene), [0.0, 20.0], "where it is mounted, at once");
    assert!(!animation::needs_frames());

    above.set(120.0);
    flush(&mut scene);
    assert_eq!(moved(&scene), [0.0, 20.0], "it sets off from where it was");
    pass(&mut scene, 0.1);
    let [_, on_way] = moved(&scene);
    assert!(on_way > 25.0 && on_way < 115.0, "{on_way}");
    pass(&mut scene, 5.0);
    assert_eq!(moved(&scene), [0.0, 120.0]);
    assert!(!animation::needs_frames());
}

#[test]
fn an_element_sent_elsewhere_on_its_way_goes_on_from_there_at_its_speed() {
    let above = signal(0.0);
    let root = column()
        .fill()
        .child(row().shrink(0.0).height(move || above.get()))
        .child(tile(MOVED));
    let mut scene = open(root);
    above.set(200.0);
    flush(&mut scene);
    pass(&mut scene, 0.08);
    let [_, before] = moved(&scene);
    pass(&mut scene, 0.01);
    let [_, turned] = moved(&scene);
    let step = turned - before;

    above.set(300.0);
    flush(&mut scene);
    assert!((moved(&scene)[1] - turned).abs() < 0.01, "no jump");
    assert_eq!(animation::trajectories().len(), 1);
    pass(&mut scene, 0.01);
    let next = moved(&scene)[1] - turned;
    assert!(next > step * 0.9 && next < step * 1.6, "{step} then {next}");
    pass(&mut scene, 5.0);
    assert_eq!(moved(&scene), [0.0, 300.0]);
}

#[test]
fn an_element_goes_along_with_what_it_is_in() {
    let above = signal(0.0);
    let group = column()
        .shrink(0.0)
        .animate_layout(Spring::default())
        .child(tile(MOVED));
    let root = column()
        .fill()
        .child(row().shrink(0.0).height(move || above.get()))
        .child(group)
        .child(tile(OTHER));
    let mut scene = open(root);

    above.set(100.0);
    flush(&mut scene);
    assert_eq!(moved(&scene), [0.0, 0.0]);
    assert_eq!(drawn(&scene, OTHER), [[0.0, 40.0]]);
    pass(&mut scene, 0.1);
    let (inner, beside) = (moved(&scene)[1], drawn(&scene, OTHER)[0][1]);
    assert!(inner < 100.0, "moved once, by the group, not twice");
    assert!((beside - inner - 40.0).abs() < 60.0);
    pass(&mut scene, 5.0);
    assert_eq!(moved(&scene), [0.0, 100.0]);
}

#[test]
fn a_view_of_another_size_has_everything_in_place_at_once() {
    let root = column().fill().child(row().grow(1.0)).child(tile(MOVED));
    let mut scene = open(root);
    assert_eq!(moved(&scene), [0.0, 360.0]);
    flush::flush(&mut scene, 300.0, 600.0, 1.0);
    assert_eq!(moved(&scene), [0.0, 560.0]);
    assert!(!animation::needs_frames());
}

#[test]
fn children_that_change_places_cross() {
    let order = signal(vec![0, 1, 2]);
    let color = |id: i32| if id == 2 { MOVED } else { OTHER };
    let tiles = column()
        .fill()
        .each(move || order.get(), |id| *id, move |id| tile(color(id)));
    let mut scene = open(tiles);
    assert_eq!(moved(&scene), [0.0, 80.0]);

    order.set(vec![2, 0, 1]);
    flush(&mut scene);
    assert_eq!(moved(&scene), [0.0, 80.0]);
    assert_eq!(drawn(&scene, OTHER), [[0.0, 0.0], [0.0, 40.0]]);
    pass(&mut scene, 5.0);
    assert_eq!(moved(&scene), [0.0, 0.0]);
    assert_eq!(drawn(&scene, OTHER), [[0.0, 40.0], [0.0, 80.0]]);

    order.set(vec![2]);
    flush(&mut scene);
    order.set(vec![3, 2]);
    flush(&mut scene);
    assert_eq!(moved(&scene), [0.0, 0.0], "a new one is put above");
    assert_eq!(drawn(&scene, OTHER), [[0.0, 0.0]], "and it is in its place");
}

#[test]
fn an_offset_of_the_element_adds_to_the_way_to_its_place() {
    let above = signal(0.0);
    let aside = signal(30.0);
    let root = column()
        .fill()
        .child(row().shrink(0.0).height(move || above.get()))
        .child(tile(MOVED).offset(move || [aside.get(), 0.0]));
    let mut scene = open(root);
    assert_eq!(moved(&scene), [30.0, 0.0]);
    above.set(100.0);
    flush(&mut scene);
    aside.set(10.0);
    flush(&mut scene);
    assert_eq!(moved(&scene), [10.0, 0.0]);
    pass(&mut scene, 5.0);
    assert_eq!(moved(&scene), [10.0, 100.0]);
}

#[test]
fn a_row_that_shows_another_index_has_its_parts_in_place_at_once() {
    let position = signal(0.0);
    let rows = list(100, 100.0, |index| {
        column()
            .child(row().height(move || (index.get() % 7) as f32 * 8.0))
            .child(tile(MOVED).height(10.0))
    });
    let root = column().fill().child(rows.fill().position(position));
    let mut scene = open(root);
    for scrolled in [150.0, 900.0, 300.0, 5_000.0] {
        position.set(scrolled);
        flush(&mut scene);
        assert!(!animation::needs_frames(), "at {scrolled}");
    }
}

#[test]
fn nothing_is_animated_where_nobody_sees_it() {
    let above = signal(0.0);
    let position = signal(0.0);
    let tiles = (0..100).map(|_| tile(OTHER));
    let page = scroll()
        .fill()
        .position(position)
        .child(row().shrink(0.0).height(move || above.get()))
        .children(tiles);
    let mut scene = open(page);
    above.set(100.0);
    flush(&mut scene);
    let way = animation::trajectories().len();
    assert!((10..=14).contains(&way), "{way} of 100 are seen to move");
    pass(&mut scene, 5.0);

    position.set(2_000.0);
    flush(&mut scene);
    above.set(0.0);
    flush(&mut scene);
    let way = animation::trajectories().len();
    assert!((10..=14).contains(&way), "{way} of 100 are seen to move");
}

#[test]
fn an_element_seen_at_either_end_of_its_way_is_seen_to_go() {
    let above = signal(1_000.0);
    let page = scroll()
        .height(200.0)
        .child(row().shrink(0.0).height(move || above.get()))
        .child(tile(MOVED));
    let mut scene = open(column().fill().child(page));
    let mut ways = |to: f32| {
        above.set(to);
        flush(&mut scene);
        let ways = animation::trajectories().len();
        pass(&mut scene, 5.0);
        ways
    };
    assert_eq!(ways(300.0), 0, "in the window, but not in the page");
    assert_eq!(ways(100.0), 1, "into sight");
    assert_eq!(ways(300.0), 1, "and out of it");
}

#[test]
fn an_element_on_its_way_out_of_sight_is_not_lost_from_sight() {
    let above = signal(0.0);
    let page = scroll()
        .fill()
        .child(row().shrink(0.0).height(move || above.get()))
        .child(tile(MOVED));
    let mut scene = open(page);
    above.set(600.0);
    flush(&mut scene);
    pass(&mut scene, 0.05);
    let [_, seen] = moved(&scene);
    assert!(seen < 300.0);
    above.set(900.0);
    flush(&mut scene);
    assert!((moved(&scene)[1] - seen).abs() < 0.01);
}

#[test]
fn what_is_in_sight_is_told_through_a_transform() {
    let above = signal(300.0);
    let grown = column()
        .size(300.0, 400.0)
        .scale(3.0)
        .child(row().shrink(0.0).height(move || above.get()))
        .child(tile(MOVED).width(300.0));
    let mut scene = open(column().fill().child(grown));
    above.set(330.0);
    flush(&mut scene);
    assert!(
        !animation::needs_frames(),
        "it is drawn under the window's foot"
    );
    above.set(200.0);
    flush(&mut scene);
    assert!(animation::needs_frames());
}

#[test]
fn the_way_to_a_place_is_told_to_the_scene_at_once() {
    let opened = signal(false);
    let root = column()
        .fill()
        .child(show(
            move || opened.get(),
            || row().height(100.0).shrink(0.0),
        ))
        .children((0..5).map(|_| tile(OTHER)))
        .child(text("below").animate_layout(Spring::default()));
    let mut scene = open(root);
    opened.set(true);
    flush(&mut scene);
    assert!(baking::bake(&mut scene));
    let tracks = scene
        .layers()
        .iter()
        .filter(|layer| layer.track().is_some());
    assert_eq!(tracks.count(), 6);
    assert!(!animation::needs_frames(), "no frame is needed");

    opened.set(false);
    flush(&mut scene);
    assert!(animation::needs_frames(), "they turn back where they are");
    pass(&mut scene, 5.0);
    assert_eq!(drawn(&scene, OTHER)[0], [0.0, 0.0]);
}

#[test]
fn cards_that_change_places_are_not_written_again_at_any_density() {
    for scale in [1.0, 2.0, 2.625, 2.8125, 3.0, 3.5] {
        let order = signal((0..23).collect::<Vec<u32>>());
        let card = |number: u32| {
            let label = text(number.to_string()).font_size(22.0);
            let mark = row().absolute().right(5.0).bottom(3.0).size(9.0, 4.5);
            let card = tile(MOVED).size(66.0, 66.0).center().child(label);
            card.child(mark.background(OTHER))
        };
        let cards = row().wrap().gap(11.0);
        let cards = cards.each(move || order.get(), |number| *number, card);
        let page = column().fill().padding(7.0).child(cards);
        let mut scene = Scene::new();
        mount(&mut scene, page, 411.43, 700.0, scale);
        flush::flush(&mut scene, 411.43, 700.0, scale);
        for layer in scene.layers_mut() {
            layer.forget_changes();
        }

        order.update(|order| order.rotate_left(7));
        flush::flush(&mut scene, 411.43, 700.0, scale);
        assert!(animation::needs_frames(), "they are on their way");
        let is_written = |layer: &Layer| layer.quads.is_dirty() || layer.glyphs.is_dirty();
        let written = scene.layers().iter().filter(|layer| is_written(layer));
        assert_eq!(written.count(), 0, "at {scale} pixels a point");
    }
}
