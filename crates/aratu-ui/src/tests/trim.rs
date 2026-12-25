use std::slice;

use crate::host::testing;
use aratu_scene::{QuadKind, QuadStyle, Radii, Rect, Scene};

use crate::host::flush;
use crate::{Corners, Gradient, Insets, Rgba, Shadow, column, mount, row, show, signal};

const RED: Rgba = Rgba::rgb(255, 0, 0);
const BLUE: Rgba = Rgba::rgb(0, 0, 255);
const SHADE: Rgba = Rgba::new(0, 0, 0, 80);
const NO_EDGE: Insets = Insets::all(0.0);

fn quads(scene: &Scene) -> Vec<(Rect, QuadStyle)> {
    let mut shown = Vec::new();
    for id in scene.order() {
        let quads = &scene[*id].quads;
        for (rect, style) in quads.rects().iter().zip(quads.styles()) {
            if rect.w > 0.0 && rect.h > 0.0 {
                shown.push((*rect, *style));
            }
        }
    }
    shown
}

fn flush(scene: &mut Scene) {
    flush::flush(scene, 200.0, 200.0, 1.0);
}

#[test]
fn a_shadow_is_under_its_element_moved_and_spread() {
    let mut scene = Scene::new();
    let shadow = Shadow {
        color: SHADE,
        blur: 6.0,
        offset: [3.0, 5.0],
        spread: 2.0,
    };
    let card = row().size(100.0, 40.0).background(RED).radius(8.0);
    let card = card.corners(Corners::TOP).shadow(shadow);
    mount(&mut scene, column().fill().child(card), 200.0, 200.0, 1.0);

    let cast = QuadStyle::shadow(SHADE, 6.0);
    let cast = cast.with_radii(Radii::each([10.0, 10.0, 0.0, 0.0]));
    let filled = QuadStyle::fill(RED).radius(8.0);
    assert_eq!(
        quads(&scene),
        [
            (Rect::new(1.0, 3.0, 104.0, 44.0), cast),
            (
                Rect::new(0.0, 0.0, 100.0, 40.0),
                filled.corners(Corners::TOP)
            ),
        ]
    );
}

#[test]
fn a_shadow_has_the_radius_of_each_corner_of_its_element() {
    let mut scene = Scene::new();
    let shadow = Shadow {
        color: SHADE,
        spread: 2.0,
        ..Shadow::default()
    };
    let bubble = row().size(100.0, 60.0).background(RED).radius(18.0);
    let bubble = bubble.corner_radius(Corners::BOTTOM_RIGHT, 4.0);
    let bubble = bubble.corner_radius(Corners::TOP_LEFT, 0.0);
    let root = column().fill().child(bubble.shadow(shadow));
    mount(&mut scene, root, 200.0, 200.0, 1.0);
    let radii = quads(&scene).into_iter().map(|(_, style)| style.radii());
    let radii: Vec<_> = radii.map(Radii::to_array).collect();
    assert_eq!(radii, [[0.0, 20.0, 20.0, 6.0], [0.0, 18.0, 18.0, 4.0]]);
}

#[test]
fn a_shadow_follows_its_signal_and_the_size_of_its_element() {
    let mut scene = Scene::new();
    let (raised, height) = (signal(1.0), signal(40.0));
    let card = row()
        .width(100.0)
        .height(move || height.get())
        .shadow(move || Shadow {
            color: SHADE,
            blur: raised.get() * 2.0,
            offset: [0.0, raised.get()],
            spread: 0.0,
        });
    mount(&mut scene, column().fill().child(card), 200.0, 200.0, 1.0);
    let cast = |blur| QuadStyle::shadow(SHADE, blur);
    let at = |y, h| Rect::new(0.0, y, 100.0, h);
    assert_eq!(quads(&scene), [(at(1.0, 40.0), cast(2.0))], "nothing else");

    raised.set(4.0);
    flush(&mut scene);
    assert_eq!(quads(&scene), [(at(4.0, 40.0), cast(8.0))]);

    height.set(60.0);
    flush(&mut scene);
    assert_eq!(quads(&scene), [(at(4.0, 60.0), cast(8.0))]);
}

#[test]
fn a_hidden_element_has_no_shadow_however_much_it_spreads() {
    let mut scene = Scene::new();
    let hidden = signal(false);
    let shadow = Shadow {
        color: SHADE,
        spread: 4.0,
        ..Shadow::default()
    };
    let card = row().size(50.0, 50.0).hidden(move || hidden.get());
    let root = column().fill().child(card.shadow(shadow));
    mount(&mut scene, root, 200.0, 200.0, 1.0);
    assert_eq!(quads(&scene).len(), 1);

    hidden.set(true);
    flush(&mut scene);
    assert_eq!(quads(&scene), []);
}

#[test]
fn a_tap_goes_through_a_shadow_and_not_through_a_line() {
    let mut scene = Scene::new();
    let (under, card) = (signal(0), signal(0));
    let far = Shadow {
        color: SHADE,
        offset: [0.0, 50.0],
        ..Shadow::default()
    };
    let line = Insets {
        bottom: 6.0,
        ..NO_EDGE
    };
    let raised = row().size(100.0, 40.0).shadow(far).border_edges(line, BLUE);
    let raised = raised.on_tap(move || card.update(|taps| *taps += 1));
    let root = column().fill().child(raised);
    let root = root.on_tap(move || under.update(|taps| *taps += 1));
    mount(&mut scene, root, 200.0, 200.0, 1.0);

    let tap = |scene: &mut Scene, y: f32| {
        testing::pointer_down(scene, 50.0, y, false, 0.0);
        testing::pointer_up(scene, 50.0, y, 0.1);
    };
    tap(&mut scene, 70.0);
    assert_eq!((under.get(), card.get()), (1, 0), "on the shadow");
    tap(&mut scene, 37.0);
    assert_eq!((under.get(), card.get()), (1, 1), "on the line");
}

#[test]
fn edges_are_lines_inside_the_sides_that_have_a_width() {
    let mut scene = Scene::new();
    let widths = Insets {
        top: 1.0,
        right: 2.0,
        bottom: 3.0,
        left: 4.0,
    };
    let lit = signal(false);
    let left = Insets {
        left: 5.0,
        ..NO_EDGE
    };
    let card = row()
        .size(100.0, 40.0)
        .border_edges(widths, BLUE)
        .border_edges(left, move || if lit.get() { RED } else { SHADE });
    mount(&mut scene, column().fill().child(card), 200.0, 200.0, 1.0);

    let line = |x, y, w, h, color| (Rect::new(x, y, w, h), QuadStyle::fill(color));
    let around = [
        line(0.0, 0.0, 100.0, 1.0, BLUE),
        line(98.0, 1.0, 2.0, 36.0, BLUE),
        line(0.0, 37.0, 100.0, 3.0, BLUE),
        line(0.0, 1.0, 4.0, 36.0, BLUE),
    ];
    let shown = quads(&scene);
    assert_eq!(shown[..4], around);
    assert_eq!(shown[4..], [line(0.0, 0.0, 5.0, 40.0, SHADE)]);

    lit.set(true);
    flush(&mut scene);
    let shown = quads(&scene);
    assert_eq!(shown[..4], around);
    assert_eq!(shown[4..], [line(0.0, 0.0, 5.0, 40.0, RED)]);
}

#[test]
fn a_gradient_takes_the_place_of_a_background_under_the_border() {
    let mut scene = Scene::new();
    let (turned, edge) = (signal(0.0), signal(BLUE));
    let band = row()
        .size(100.0, 40.0)
        .radius(6.0)
        .background(SHADE)
        .border(2.0, move || edge.get())
        .gradient(move || Gradient::new([RED, BLUE]).angle(turned.get()));
    mount(&mut scene, column().fill().child(band), 200.0, 200.0, 1.0);

    let at = Rect::new(0.0, 0.0, 100.0, 40.0);
    let filled = |radians| QuadStyle::gradient(RED, BLUE, radians).radius(6.0);
    let line = |color| {
        let line = QuadStyle::fill(Rgba::TRANSPARENT).border(2.0, color);
        line.radius(6.0)
    };
    assert_eq!(quads(&scene), [(at, filled(0.0)), (at, line(BLUE))]);

    turned.set(1.5);
    edge.set(RED);
    flush(&mut scene);
    assert_eq!(quads(&scene), [(at, filled(1.5)), (at, line(RED))]);
}

fn gradients(scene: &Scene) -> Vec<Gradient> {
    let of_style = |style: QuadStyle| match style.kind() {
        QuadKind::Ramp { number } => scene.ramps.get(number).cloned(),
        _ => None,
    };
    let styles = quads(scene).into_iter().map(|(_, style)| style);
    styles.filter_map(of_style).collect()
}

#[test]
fn a_gradient_may_have_any_number_of_colors_from_one_moment_to_the_next() {
    let mut scene = Scene::new();
    let colors = signal(vec![RED, SHADE, BLUE]);
    let band = row().size(100.0, 40.0).radius(6.0).border(1.0, RED);
    let band = band.gradient(move || Gradient::new(colors.get()));
    let still = Gradient::new([(0.0, RED), (0.2, BLUE)]).between([0.0, 0.5], [0.5, 0.5]);
    let root = column().fill().child(band);
    let root = root.child(row().size(100.0, 40.0).gradient(still.clone()));
    mount(&mut scene, root, 200.0, 200.0, 1.0);
    let first = Gradient::new([RED, SHADE, BLUE]);
    assert_eq!(gradients(&scene), [first, still.clone()]);
    let [(_, shown), ..] = quads(&scene)[..] else {
        panic!("nothing is shown");
    };
    assert_eq!(shown.radii(), Radii::all(6.0));

    colors.set(vec![RED, BLUE, BLUE]);
    flush(&mut scene);
    let other = Gradient::new([RED, BLUE, BLUE]);
    assert_eq!(gradients(&scene), [other.clone(), still.clone()]);
    colors.set(vec![RED, BLUE]);
    flush(&mut scene);
    assert_eq!(gradients(&scene), slice::from_ref(&still));
    let two = Gradient::new([RED, BLUE]).style().radius(6.0);
    assert_eq!(quads(&scene)[0].1, two);
    colors.set(vec![RED, BLUE, BLUE]);
    flush(&mut scene);
    assert_eq!(gradients(&scene), [other, still]);
}

#[test]
fn all_that_an_element_paints_leaves_with_it() {
    let mut scene = Scene::new();
    let there = signal(true);
    let shadow = Shadow {
        color: SHADE,
        blur: 3.0,
        ..Shadow::default()
    };
    let colors = Gradient::new([RED, BLUE, RED]);
    let root = column().fill().child(show(
        move || there.get(),
        move || {
            let card = row().size(100.0, 40.0).shadow(shadow);
            let card = card.gradient(colors.clone());
            card.border(1.0, RED).border_edges(Insets::all(1.0), BLUE)
        },
    ));
    mount(&mut scene, root, 200.0, 200.0, 1.0);
    assert_eq!(quads(&scene).len(), 7);

    there.set(false);
    flush(&mut scene);
    assert_eq!(quads(&scene), []);

    there.set(true);
    flush(&mut scene);
    let first = quads(&scene)[0].1;
    assert!(first.is_shadow(), "still under the rest");
    assert_eq!(quads(&scene).len(), 7);
}
