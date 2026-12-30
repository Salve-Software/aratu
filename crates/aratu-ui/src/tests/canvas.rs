mod images;
mod texts;

use std::cell::Cell;
use std::f32::consts::{FRAC_PI_2, PI};
use std::rc::Rc;

use crate::canvas::{Canvas, Path, Stroke, canvas};
use crate::host::sketches::SHARES_PIXELS;
use crate::host::testing;
use aratu_scene::Scene;

use crate::host::flush;
use crate::{
    Corners, Element, Gradient, Headless, Rect, Rgba, Signal, column, mount, row, scroll, signal,
};

const RED: Rgba = Rgba::rgb(255, 0, 0);
const BLUE: Rgba = Rgba::rgb(0, 0, 255);
const NOTHING: [u8; 4] = [255; 4];

fn show(element: impl FnOnce() -> Element) -> Headless {
    let mut app = Headless::new(60.0, 40.0, 2.0, || {
        column().fill().child(element().size(60.0, 40.0))
    });
    app.set_background(Rgba::WHITE);
    app
}

fn draw(draw: impl Fn(&mut Canvas) + 'static) -> Headless {
    show(|| canvas(draw))
}

fn at(app: &mut Headless, [x, y]: [f32; 2]) -> [u8; 4] {
    let picture = app.picture();
    let [column, row] = [x, y].map(|side| (side * 2.0) as usize);
    let texel = (row * picture.width() as usize + column) * 4;
    let pixels = picture.pixels();
    pixels[texel..][..4].try_into().expect("four channels")
}

#[test]
fn shapes_are_where_the_app_put_them_one_over_the_other() {
    let mut app = draw(|canvas| {
        assert_eq!(canvas.size(), [60.0, 40.0]);
        canvas.fill(&Path::circle([20.0, 20.0], 10.0), RED);
        canvas.fill(&Path::rect(Rect::new(25.0, 5.0, 20.0, 30.0)), BLUE);
        let line = Path::line([[0.0, 37.0], [60.0, 37.0]]);
        canvas.stroke(&line, Stroke::new(2.0), RED);
    });
    let places = [[20.0, 20.0], [28.0, 20.0], [11.0, 11.0], [50.0, 37.0]];
    let colors = places.map(|place| at(&mut app, place));
    assert_eq!(colors, [RED.0, BLUE.0, NOTHING, RED.0]);
}

#[test]
fn it_is_drawn_again_when_its_size_or_what_it_read_changes() {
    let (height, width) = (signal(10.0), signal(60.0));
    let draws = Rc::new(Cell::new(0));
    let seen = Rc::clone(&draws);
    let bar = move |canvas: &mut Canvas| {
        seen.set(seen.get() + 1);
        let [across, _] = canvas.size();
        let bar = Rect::new(across - 10.0, 0.0, 10.0, height.get());
        canvas.fill(&Path::rect(bar), RED);
    };
    let mut app = Headless::new(60.0, 40.0, 2.0, move || {
        let bar = canvas(bar).width(move || width.get()).height(40.0);
        row().fill().child(bar)
    });
    app.set_background(Rgba::WHITE);
    assert_eq!((at(&mut app, [55.0, 5.0]), draws.get()), (RED.0, 1));
    assert_eq!(at(&mut app, [55.0, 15.0]), NOTHING);
    height.set(20.0);
    app.settle();
    assert_eq!((at(&mut app, [55.0, 15.0]), draws.get()), (RED.0, 2));
    width.set(30.0);
    app.settle();
    assert_eq!((at(&mut app, [25.0, 5.0]), draws.get()), (RED.0, 3));
    assert_eq!(at(&mut app, [55.0, 5.0]), NOTHING);
    app.advance(0.5);
    assert_eq!(draws.get(), 3, "nothing changed");
}

#[test]
fn only_what_is_drawn_takes_memory_and_only_while_it_is_near_sight() {
    let (size, position) = (signal(10.0), signal(0.0));
    let mut app = Headless::new(60.0, 40.0, 2.0, move || {
        let dot = canvas(move |canvas| {
            let side = size.get();
            canvas.fill(&Path::rect(Rect::new(3.0, 4.0, side, side)), RED);
        });
        let empty = canvas(|_| {});
        let page = scroll().fill().position(position);
        let below = row().height(4_000.0).shrink(0.0);
        let page = page.child(dot.height(40.0).shrink(0.0));
        page.child(empty.height(40.0).shrink(0.0)).child(below)
    });
    let bytes = |app: &Headless| app.scene().images.bytes();
    assert_eq!(bytes(&app), 20 * 20 * 4);
    for side in 11..=30 {
        size.set(side as f32);
        app.advance(0.02);
    }
    assert_eq!(bytes(&app), 88 * 72 * 4, "one image, with room to grow");
    position.set(3_000.0);
    app.settle();
    assert_eq!(bytes(&app), 0);
    position.set(0.0);
    app.settle();
    assert_eq!(bytes(&app), 60 * 60 * 4);
}

#[test]
fn the_app_can_measure_a_canvas_which_still_knows_its_own_size() {
    let size = signal([0.0; 2]);
    let mut app = show(move || {
        let square = canvas(|canvas| {
            let [width, height] = canvas.size();
            let whole = Rect::new(0.0, 0.0, width, height);
            canvas.fill(&Path::rect(whole), RED);
        });
        square.measure(size)
    });
    assert_eq!(size.get(), [60.0, 40.0]);
    assert_eq!(at(&mut app, [55.0, 35.0]), RED.0);
}

#[test]
fn a_part_that_moves_leaves_the_rest_as_if_it_were_drawn_anew() {
    let chart = |canvas: &mut Canvas, at: f32| {
        let points = (0..=12).map(|step| [step as f32 * 5.0, 20.0 + 15.0 * (step as f32).sin()]);
        canvas.stroke(&Path::curve(points), Stroke::new(3.0), RED);
        canvas.fill(&Path::circle([at, 20.0], 6.0), BLUE.with_opacity(0.6));
    };
    let places = [-4.7, 2.6, 9.9, 9.9, 30.0, 58.0, 70.0, 12.0];
    let place = signal(0.0);
    let mut app = draw(move |canvas| chart(canvas, place.get()));
    let mut moved = Vec::new();
    for at in places {
        place.set(at);
        app.advance(0.01);
        moved.push(app.picture());
    }
    for (at, moved) in places.into_iter().zip(moved) {
        let mut anew = draw(move |canvas| chart(canvas, at));
        let anew = anew.picture();
        let pairs = moved
            .pixels()
            .into_owned()
            .into_iter()
            .zip(anew.pixels().into_owned());
        let most = pairs.map(|(one, other)| one.abs_diff(other)).max();
        assert!(most <= Some(1), "at {at}: off by {most:?}");
    }
}

#[test]
fn canvases_that_change_in_turns_do_not_mix_their_pictures() {
    let bar = |place: Signal<f32>| {
        let bar = canvas(move |canvas| {
            let bar = Rect::new(place.get(), 0.0, 6.0, 6.0);
            canvas.fill(&Path::rect(bar), RED);
        });
        bar.size(60.0, 6.0)
    };
    let all = move |places: [Signal<f32>; 6]| show(move || column().children(places.map(bar)));
    let places = [0.0; 6].map(signal);
    let mut app = all(places);
    let mut turns = Vec::new();
    for step in 1..30_usize {
        for turn in [step % 2, step % 3, step * 5 % 6] {
            places[turn].set((step * 7 % 50 + turn) as f32);
        }
        app.advance(0.01);
        turns.push((places.map(Signal::get), app.picture()));
    }
    for (places, picture) in turns {
        assert_eq!(picture, all(places.map(signal)).picture(), "{places:?}");
    }
}

#[test]
fn canvases_that_change_together_are_each_painted_in_part() {
    let place = signal(0.0);
    let chart = move |_| {
        let chart = canvas(move |canvas| {
            canvas.fill(&Path::rect(Rect::new(0.0, 0.0, 60.0, 10.0)), BLUE);
            let mark = Rect::new(place.get(), 2.0, 4.0, 6.0);
            canvas.fill(&Path::rect(mark), RED);
        });
        chart.size(60.0, 10.0)
    };
    let mut scene = Scene::new();
    let charts = column().children([0, 1, 2].map(chart));
    mount(&mut scene, charts, 60.0, 40.0, 1.0);
    let mut move_to = |to: f32| {
        place.set(to);
        flush::flush(&mut scene, 60.0, 40.0, 1.0);
        scene.images.take_updates()
    };
    drop(move_to(1.0));
    for to in [2.0, 3.0, 5.0] {
        let updates = move_to(to);
        let sizes = updates.iter().map(|(_, part)| [part.width, part.height]);
        let small = sizes.filter(|[width, height]| *width <= 6 && *height == 6);
        assert_eq!((updates.len(), small.count()), (3, 3), "{updates:?}");
    }
}

#[test]
fn a_canvas_that_changes_is_painted_in_the_memory_of_its_image() {
    let place = signal(0.0);
    let chart = canvas(move |canvas| {
        canvas.fill(&Path::rect(Rect::new(0.0, 0.0, 60.0, 10.0)), BLUE);
        canvas.fill(&Path::rect(Rect::new(place.get(), 0.0, 4.0, 10.0)), RED);
    });
    let mut scene = Scene::new();
    mount(&mut scene, chart.size(60.0, 10.0), 60.0, 10.0, 1.0);
    let mut address_with_red_at = |to: usize| {
        place.set(to as f32);
        flush::flush(&mut scene, 60.0, 10.0, 1.0);
        let (_, image) = scene.images.slot(0).expect("its image");
        assert_eq!(image.pixels()[4 * to..][..4], [255, 0, 0, 255]);
        assert_eq!(image.pixels()[4 * (to + 4)..][..4], [0, 0, 255, 255]);
        image.address()
    };
    let first = address_with_red_at(10);
    assert_eq!([20, 40, 5].map(address_with_red_at), [first; 3]);
}

#[test]
fn no_more_of_the_last_pictures_are_kept_than_a_screen_takes() {
    let is_shared_with_the_system = cfg!(target_vendor = "apple");
    SHARES_PIXELS.set(is_shared_with_the_system);
    let kept = if is_shared_with_the_system { 2 } else { 3 };
    let place = signal(0.0);
    let map = move |_| {
        let map = canvas(move |canvas| {
            let mark = |x: f32, y: f32| Path::rect(Rect::new(x, y, 10.0, 10.0));
            canvas.fill(&mark(place.get(), 0.0), RED);
            canvas.fill(&mark(1_990.0, 990.0), RED);
        });
        map.size(2_000.0, 1_000.0)
    };
    let size = [2_000.0, 3_000.0];
    let maps = move || column().children([0, 1, 2].map(map));
    let mut app = Headless::new(size[0], size[1], 1.0, maps);
    assert_eq!(testing::last_pictures(), 0, "they may never change");
    for to in [1.0, 2.0, 3.0] {
        place.set(to);
        app.advance(0.01);
        assert_eq!(testing::last_pictures(), kept);
    }
    app.advance(1.5);
    assert_eq!(testing::last_pictures(), 0);
    SHARES_PIXELS.set(false);
}

#[test]
fn a_canvas_that_comes_after_another_shows_its_own_drawing() {
    let bar = |place: Signal<f32>| {
        let bar = canvas(move |canvas| {
            canvas.fill(&Path::rect(Rect::new(0.0, 0.0, 60.0, 20.0)), BLUE);
            let bar = Rect::new(place.get(), 0.0, 6.0, 20.0);
            canvas.fill(&Path::rect(bar), RED);
        });
        bar.size(60.0, 20.0)
    };
    let are_shown = [signal(true), signal(false)];
    let places = [signal(0.0), signal(0.0)];
    let mut app = show(move || {
        let shown = |at: usize| crate::show(are_shown[at], move || bar(places[at]));
        column().child(shown(0)).child(shown(1))
    });
    for to in [20.0, 40.0] {
        places[0].set(to);
        app.advance(0.01);
    }
    for (at, is_shown) in [(0, false), (1, true)] {
        are_shown[at].set(is_shown);
        app.advance(0.01);
    }
    places[1].set(40.0);
    app.advance(0.01);
    let colors = [43.0, 3.0].map(|x| at(&mut app, [x, 10.0]));
    assert_eq!(colors, [RED.0, BLUE.0]);
}

#[test]
fn a_line_that_is_written_changes_only_a_part_of_its_image() {
    let count = signal(1);
    let pad = canvas(move |canvas| {
        let points = (0..count.get()).map(|at| [at as f32, 20.0 + 9.0 * (at as f32 / 5.0).sin()]);
        canvas.stroke(
            &Path::line([[0.0, 1.0], [60.0, 1.0]]),
            Stroke::new(1.0),
            BLUE,
        );
        canvas.stroke(&Path::line(points), Stroke::new(2.0).rounded(), RED);
    });
    let mut scene = Scene::new();
    mount(&mut scene, pad.size(60.0, 40.0), 60.0, 40.0, 1.0);
    let mut write = |to| {
        count.set(to);
        flush::flush(&mut scene, 60.0, 40.0, 1.0);
        scene.images.take_updates()
    };
    (2..6).for_each(|to| drop(write(to)));
    for to in 6..60 {
        let updates = write(to);
        let [(_, region)] = updates[..] else {
            panic!("{updates:?} for {to} points");
        };
        assert!(region.width * region.height <= 48, "{region:?}");
    }
    assert_eq!(scene.images.len(), 1);
}

#[test]
fn two_marks_in_opposite_corners_change_two_small_parts_of_an_image() {
    let by = signal(0.0);
    let map = canvas(move |canvas| {
        canvas.fill(&Path::rect(Rect::new(0.0, 0.0, 200.0, 100.0)), BLUE);
        for [x, y] in [[10.0, 10.0], [170.0, 80.0]] {
            let mark = Rect::new(x + by.get(), y, 10.0, 10.0);
            canvas.fill(&Path::rect(mark), RED);
        }
    });
    let mut scene = Scene::new();
    mount(&mut scene, map.size(200.0, 100.0), 200.0, 100.0, 1.0);
    let mut move_by = |to| {
        by.set(to);
        flush::flush(&mut scene, 200.0, 100.0, 1.0);
        scene.images.take_updates()
    };
    drop(move_by(1.0));
    let updates = move_by(3.0);
    let sizes = updates
        .iter()
        .map(|(_, region)| [region.width, region.height]);
    assert_eq!(sizes.collect::<Vec<_>>(), [[12, 10]; 2], "{updates:?}");
}

#[test]
fn another_drawing_in_the_same_place_is_a_change_of_the_scene() {
    let color = signal(RED);
    let square = canvas(move |canvas| {
        let [width, height] = canvas.size();
        canvas.fill(&Path::rect(Rect::new(0.0, 0.0, width, height)), color.get());
    });
    let mut scene = Scene::new();
    mount(&mut scene, square.size(20.0, 20.0), 60.0, 40.0, 1.0);
    let layers = scene.order().to_vec();
    let is_changed = |scene: &mut Scene| {
        let mut layers = layers.iter();
        let is_other = layers.any(|layer| scene[*layer].pictures.is_dirty());
        let is_updated = !scene.images.take_updates().is_empty();
        for layer in scene.layers_mut() {
            layer.pictures.forget_changes();
        }
        is_other || is_updated
    };
    assert!(is_changed(&mut scene));
    flush::flush(&mut scene, 60.0, 40.0, 1.0);
    assert!(!is_changed(&mut scene), "nothing changed");
    for other in [BLUE, RED, BLUE] {
        color.set(other);
        flush::flush(&mut scene, 60.0, 40.0, 1.0);
        assert!(is_changed(&mut scene));
    }
}

#[test]
fn what_was_painted_is_kept_only_while_the_drawing_changes() {
    let side = signal(10.0);
    let mut app = draw(move |canvas| {
        let side = side.get();
        canvas.fill(&Path::rect(Rect::new(0.0, 0.0, side, side)), RED);
    });
    assert_eq!(testing::next_release(), None, "it may never change");
    side.set(12.0);
    app.advance(0.01);
    assert!(testing::next_release().is_some());
    app.advance(1.5);
    assert_eq!(testing::next_release(), None);
}

#[test]
fn a_gradient_goes_over_a_path_as_over_an_element() {
    for radians in [0.0, FRAC_PI_2, PI, 2.2, -0.7] {
        let blue = Rgba::new(0, 0, 255, 100);
        let of_two = Gradient::new([RED, blue]).angle(radians);
        let of_three = Gradient::new([(0.0, RED), (0.3, blue), (0.8, BLUE)]).angle(radians);
        assert_same_on_a_path_and_an_element(&of_two);
        assert_same_on_a_path_and_an_element(&of_three);
        let ends = [[0.2, 0.0], [0.7, radians]];
        assert_same_on_a_path_and_an_element(&of_three.clone().between(ends[0], ends[1]));
        assert_same_on_a_path_and_an_element(&of_three.stretched_between(ends[0], ends[1]));
    }
}

fn assert_same_on_a_path_and_an_element(gradient: &Gradient) {
    let of_element = gradient.clone();
    let mut element = show(move || row().gradient(of_element.clone()));
    let of_path = gradient.clone();
    let mut drawn = draw(move |canvas| {
        let [width, height] = canvas.size();
        let whole = Path::rect(Rect::new(0.0, 0.0, width, height));
        canvas.fill(&whole, of_path.clone());
    });
    for place in [[1.0, 1.0], [30.0, 20.0], [58.0, 3.0], [10.0, 35.0]] {
        let (one, other) = (at(&mut element, place), at(&mut drawn, place));
        let off = one
            .iter()
            .zip(other)
            .map(|(one, other)| one.abs_diff(other));
        let most = off.max().expect("four channels");
        assert!(most <= 3, "{gradient:?} at {place:?}: {one:?}, {other:?}");
    }
}

#[test]
fn a_clip_cuts_and_a_fade_is_of_the_whole() {
    let mut app = draw(|canvas| {
        let whole = Path::rect(Rect::new(0.0, 0.0, 60.0, 40.0));
        canvas.clip(&Path::circle([15.0, 20.0], 10.0), |canvas| {
            canvas.fill(&whole, BLUE);
        });
        canvas.fade(0.5, |canvas| {
            canvas.fill(&Path::rect(Rect::new(30.0, 0.0, 20.0, 40.0)), RED);
            canvas.fill(&Path::rect(Rect::new(40.0, 0.0, 20.0, 40.0)), BLUE);
        });
    });
    assert_eq!(at(&mut app, [15.0, 20.0]), BLUE.0);
    assert_eq!(at(&mut app, [2.0, 2.0]), NOTHING);
    let faded = at(&mut app, [45.0, 20.0]);
    let off = faded.iter().zip([128, 128, 255, 255]);
    let most = off.map(|(is, wanted)| is.abs_diff(wanted)).max();
    assert!(most <= Some(1), "no red through the blue: {faded:?}");
}

#[test]
fn a_clip_to_a_box_cuts_as_one_to_any_other_path() {
    let picture = |inside: Path| {
        let mut app = draw(move |canvas| {
            canvas.clip(&inside, |canvas| {
                canvas.fill(&Path::circle([12.0, 10.0], 9.0), BLUE);
                let line = Path::line([[0.0, 0.0], [30.0, 40.0], [60.0, 2.0]]);
                canvas.stroke(&line, Stroke::new(4.0).rounded(), RED);
            });
        });
        app.picture().pixels().into_owned()
    };
    for [left, top, right, bottom] in [[10.0, 5.0, 44.0, 30.0], [10.3, 5.6, 44.7, 30.1]] {
        let corners = [[left, top], [right, top], [right, bottom], [left, bottom]];
        let between = [f32::midpoint(left, right), top];
        let with_five = [corners[0], between, corners[1], corners[2], corners[3]];
        let (of_box, other) = (picture(Path::line(corners)), picture(Path::line(with_five)));
        let pairs = of_box.iter().zip(&other);
        let most = pairs.map(|(one, other)| one.abs_diff(*other)).max();
        assert!(most <= Some(1), "off by {most:?}");
    }
}

#[test]
fn rounded_corners_cut_the_element_and_not_what_is_drawn_in_it() {
    let mut app = show(|| {
        let drawn = canvas(|canvas| {
            canvas.fill(&Path::rect(Rect::new(0.0, 20.0, 60.0, 20.0)), RED);
        });
        drawn.radius(12.0).corners(Corners::ALL)
    });
    assert_eq!(
        at(&mut app, [0.5, 21.0]),
        RED.0,
        "half way down is no corner"
    );
    assert_eq!(at(&mut app, [0.5, 39.0]), NOTHING);
}

#[test]
fn a_curve_stays_between_the_points_it_goes_through() {
    let points = [
        [0.0, 10.0],
        [10.0, 10.0],
        [20.0, 90.0],
        [25.0, 95.0],
        [60.0, 5.0],
    ];
    let curve = Path::curve(points);
    let Rect { x, y, w, h } = curve.bounds();
    assert!(
        (y - 5.0).abs() < 0.01 && (y + h - 95.0).abs() < 0.01,
        "{y} and {h} more"
    );
    assert_eq!((x, w), (0.0, 60.0));
    let still = Path::curve([[1.0, 2.0]; 3]);
    assert_eq!(still.bounds(), Rect::new(1.0, 2.0, 0.0, 0.0));
    assert_eq!(still, Path::line([[1.0, 2.0]; 2]), "a dot, as a line is");
    assert_eq!(Path::curve([]), Path::new());
}

#[test]
fn arcs_are_as_long_as_they_should_and_close_into_circles() {
    let around = |path: &Path| {
        let Rect { x, y, w, h } = path.bounds();
        [x, y, w, h].map(f32::round)
    };
    let quarter = Path::arc([50.0, 50.0], 40.0, 0.0, FRAC_PI_2);
    assert_eq!(
        around(&quarter),
        [50.0, 50.0, 40.0, 40.0],
        "right to bottom"
    );
    let back = Path::arc([50.0, 50.0], 40.0, 0.0, -PI);
    assert_eq!(around(&back), [10.0, 10.0, 80.0, 40.0], "over the top");
    let circle = Path::circle([50.0, 50.0], 40.0);
    assert_eq!(around(&circle), [10.0, 10.0, 80.0, 80.0]);
    let button = Path::rounded_rect(Rect::new(5.0, 5.0, 30.0, 10.0), 99.0);
    assert_eq!(around(&button), [5.0, 5.0, 30.0, 10.0]);
}

#[test]
fn numbers_that_are_none_draw_nothing_and_large_ones_do_no_harm() {
    let mut app = draw(|canvas| {
        let zero = canvas.size()[0] - 60.0;
        let values = [1.0, zero / zero, 1.0 / zero, -1.0 / zero, 1e30, f32::MIN];
        let points = || values.iter().map(|value| [*value, value / 3.0]);
        for path in [Path::line(points()), Path::curve(points())] {
            canvas.fill(&path, RED);
            canvas.stroke(&path, Stroke::new(1.0).rounded().dashed([1.0, 2.0]), BLUE);
        }
        for value in values {
            canvas.fill(&Path::arc([value, 1.0], value, value, value), RED);
            canvas.stroke(&Path::circle([5.0; 2], 2.0), Stroke::new(value), RED);
            canvas.fade(value, |canvas| {
                canvas.fill(&Path::rect(Rect::default()), RED);
            });
        }
    });
    app.picture();
}
