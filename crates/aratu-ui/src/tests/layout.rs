use aratu_scene::{Rect, Scene};

use crate::host::flush;
use crate::{Align, Element, Justify, Rgba, column, mount, row, signal, text};

const RED: Rgba = Rgba::rgb(255, 0, 0);
const LONG: &str = "a text much longer than the share it has";

fn block(width: f32, height: f32) -> Element {
    row().size(width, height).background(RED)
}

fn boxes(scene: &Scene) -> Vec<[f32; 4]> {
    let mut boxes = Vec::new();
    for id in scene.order() {
        let rects = scene[*id].quads.rects().iter();
        boxes.extend(rects.map(|rect| [rect.x, rect.y, rect.w, rect.h]));
    }
    boxes
}

fn laid_out(root: Element) -> Vec<[f32; 4]> {
    let mut scene = Scene::new();
    mount(&mut scene, root, 200.0, 100.0, 1.0);
    boxes(&scene)
}

fn feet(scene: &Scene) -> Vec<f32> {
    let bottom = |rect: &Rect| rect.y + rect.h;
    let layers = scene.order().iter().map(|id| &scene[*id].glyphs);
    let rects = layers.flat_map(|quads| quads.rects());
    rects.filter(|rect| rect.w > 0.0).map(bottom).collect()
}

#[test]
fn children_sit_across_a_row_where_it_says() {
    let tops = |align| {
        let children = row().fill().align(align);
        let children = children.child(block(20.0, 10.0)).child(block(20.0, 30.0));
        laid_out(children)
            .iter()
            .map(|rect| rect[1])
            .collect::<Vec<_>>()
    };
    assert_eq!(tops(Align::Start), [0.0, 0.0]);
    assert_eq!(tops(Align::Center), [45.0, 35.0]);
    assert_eq!(tops(Align::End), [90.0, 70.0]);

    let stretched = row().fill().child(row().width(20.0).background(RED));
    assert_eq!(laid_out(stretched), [[0.0, 0.0, 20.0, 100.0]]);
}

#[test]
fn children_sit_along_a_row_where_it_says() {
    let lefts = |justify| {
        let children = row().fill().justify(justify);
        let children = children.child(block(20.0, 10.0)).child(block(60.0, 10.0));
        laid_out(children)
            .iter()
            .map(|rect| rect[0])
            .collect::<Vec<_>>()
    };
    assert_eq!(lefts(Justify::Start), [0.0, 20.0]);
    assert_eq!(lefts(Justify::Center), [60.0, 80.0]);
    assert_eq!(lefts(Justify::End), [120.0, 140.0]);
    assert_eq!(lefts(Justify::SpaceBetween), [0.0, 140.0]);
    assert_eq!(lefts(Justify::SpaceAround), [30.0, 110.0]);
    assert_eq!(lefts(Justify::SpaceEvenly), [40.0, 100.0]);
}

#[test]
fn a_reversed_row_ends_where_it_starts() {
    let tags = row().fill().reverse().wrap().column_gap(20.0).row_gap(5.0);
    let tags = tags
        .align(Align::Start)
        .children([80.0; 3].map(|width| block(width, 30.0)));
    let corners: Vec<_> = laid_out(tags).iter().map(|[x, y, ..]| [*x, *y]).collect();
    assert_eq!(corners, [[120.0, 0.0], [20.0, 0.0], [120.0, 53.0]]);
}

#[test]
fn a_child_can_sit_apart_from_the_others() {
    let children = column().fill().align(Align::Center);
    let children = children
        .child(block(20.0, 10.0))
        .child(block(20.0, 10.0).align_self(Align::End));
    let lefts: Vec<_> = laid_out(children).iter().map(|rect| rect[0]).collect();
    assert_eq!(lefts, [90.0, 180.0]);
}

#[test]
fn shares_split_the_room_whatever_is_in_them() {
    let mut scene = Scene::new();
    let share = signal(1.0);
    let root = row()
        .fill()
        .child(block(20.0, 10.0))
        .child(row().background(RED).flex(1.0).child(text(LONG)))
        .child(row().background(RED).flex(move || share.get()));
    mount(&mut scene, root, 200.0, 100.0, 1.0);
    let across = |scene: &Scene| {
        let boxes = boxes(scene);
        boxes
            .iter()
            .map(|rect| [rect[0], rect[2]])
            .collect::<Vec<_>>()
    };
    assert_eq!(across(&scene), [[0.0, 20.0], [20.0, 90.0], [110.0, 90.0]]);

    share.set(2.0);
    flush::flush(&mut scene, 200.0, 100.0, 1.0);
    assert_eq!(across(&scene), [[0.0, 20.0], [20.0, 60.0], [80.0, 120.0]]);
}

#[test]
fn a_share_is_no_narrower_than_the_least_it_was_given() {
    let root = row()
        .fill()
        .child(row().background(RED).min_width(150.0).flex(1.0))
        .child(row().background(RED).flex(1.0));
    let across: Vec<_> = laid_out(root).iter().map(|rect| rect[2]).collect();
    assert_eq!(across, [150.0, 50.0]);
}

#[test]
fn a_size_can_be_a_part_of_the_parents_and_has_limits() {
    let parts = column()
        .fill()
        .child(
            row()
                .background(RED)
                .width_fraction(0.25)
                .height_fraction(0.1),
        )
        .child(
            row()
                .background(RED)
                .width_fraction(0.9)
                .max_width(120.0)
                .height(10.0),
        )
        .child(
            row()
                .background(RED)
                .align_self(Align::Start)
                .min_width(30.0)
                .min_height(5.0),
        )
        .child(row().background(RED).height(90.0).max_height(15.0));
    let sizes: Vec<_> = laid_out(parts)
        .iter()
        .map(|rect| [rect[2], rect[3]])
        .collect();
    assert_eq!(
        sizes,
        [[50.0, 10.0], [120.0, 10.0], [30.0, 5.0], [200.0, 15.0]]
    );
}

#[test]
fn texts_of_any_size_can_stand_on_one_line() {
    let mut scene = Scene::new();
    let root = row()
        .align(Align::Baseline)
        .child(text("x").font_size(30.0).line_height(50.0))
        .child(text("x").font_size(12.0).padding(7.0))
        .child(column().child(text("x").font_size(20.0)).child(text("")));
    let aside = row().child(text("x").font_size(12.0));
    let root = column().fill().child(root).child(aside);
    mount(&mut scene, root, 200.0, 100.0, 1.0);

    let feet = feet(&scene);
    assert_eq!(feet.len(), 4);
    assert!(feet[..3].iter().all(|foot| *foot == feet[0]), "{feet:?}");
    assert!(feet[0] > 25.0 && feet[3] > feet[0], "{feet:?}");
}

#[test]
fn a_text_with_no_letters_yet_already_stands_on_the_line() {
    let written = signal(String::new());
    let mut scene = Scene::new();
    let line = row()
        .align(Align::Baseline)
        .child(block(10.0, 30.0))
        .child(text(move || written.get()).font_size(20.0).background(RED));
    mount(&mut scene, column().fill().child(line), 200.0, 100.0, 1.0);
    let before = boxes(&scene)[1][1];

    written.set("x".to_owned());
    flush::flush(&mut scene, 200.0, 100.0, 1.0);
    assert_eq!(boxes(&scene)[1][1], before);
    assert_eq!(feet(&scene), [30.0]);
}

#[test]
fn a_line_is_as_thick_wherever_it_is_and_is_never_lost() {
    for (scale, thick, pixels) in [(2.625, 1.0, 3.0), (3.5, 1.0, 4.0), (2.625, 0.1, 1.0)] {
        let line = Rgba::rgb(1, 2, 3);
        let rows = (0..30).map(|_| {
            column()
                .shrink(0.0)
                .child(row().height(17.3))
                .child(row().height(thick).shrink(0.0).background(line))
        });
        let mut scene = Scene::new();
        mount(&mut scene, column().children(rows), 100.0, 900.0, scale);
        let quads = scene.layers().iter().flat_map(|layer| {
            let quads = layer.quads.rects().iter().zip(layer.quads.styles());
            quads.filter(|(_, style)| style.fill == line)
        });
        let lines: Vec<f32> = quads.map(|(rect, _)| rect.h * scale).collect();
        assert_eq!(lines.len(), 30);
        let same = lines.iter().all(|line| (line - pixels).abs() < 1e-3);
        assert!(same, "{scale}: {lines:?}");
    }
}

fn paddings(padded: Element) -> [f32; 4] {
    let inside = row().grow(1.0).background(RED);
    let [x, y, width, height] = laid_out(padded.size(200.0, 100.0).child(inside))[0];
    [x, y, 200.0 - x - width, 100.0 - y - height]
}

#[test]
fn a_padding_can_be_set_for_each_side() {
    let sides = row().padding_left(1.0).padding_top(2.0);
    let sides = sides.padding_right(3.0).padding_bottom(4.0);
    assert_eq!(paddings(sides), [1.0, 2.0, 3.0, 4.0]);
    let both = row().padding_horizontal(12.0).padding_vertical(6.0);
    assert_eq!(paddings(both), [12.0, 6.0, 12.0, 6.0]);
}

#[test]
fn of_two_paddings_of_a_side_the_later_one_counts() {
    assert_eq!(
        paddings(row().padding(16.0).padding_top(0.0))[..2],
        [16.0, 0.0]
    );
    let size = signal(16.0);
    let mut scene = Scene::new();
    let inside = row().grow(1.0).background(RED);
    let padded = row().fill().padding(size).padding_top(5.0);
    mount(&mut scene, padded.child(inside), 200.0, 100.0, 1.0);
    assert_eq!(boxes(&scene)[0][..2], [16.0, 5.0]);
    size.set(30.0);
    flush::flush(&mut scene, 200.0, 100.0, 1.0);
    assert_eq!(
        boxes(&scene)[0][..2],
        [30.0, 5.0],
        "also as a signal changes"
    );
}
