use aratu_scene::{Placement, Rect, Scene};

use crate::host::{baking, flush};
use crate::{
    Element, Rgba, Shadow, Signal, Spring, Transition, animation, column, image, mount, row,
    scroll, show, signal, text,
};

const BOX: Rgba = Rgba::rgb(255, 0, 0);
const BELOW: Rgba = Rgba::rgb(0, 0, 255);
const INSIDE: Rgba = Rgba::rgb(0, 160, 0);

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

fn boxes(scene: &Scene, color: Rgba) -> Vec<(Rect, Option<Rect>)> {
    let mut drawn = Vec::new();
    for id in scene.order() {
        let layer = &scene[*id];
        let Placement {
            offset: [x, y],
            stretch: [wider, taller],
            clip,
            ..
        } = layer.placement();
        for (rect, style) in layer.quads.rects().iter().zip(layer.quads.styles()) {
            if style.fill == color && rect.w.max(rect.h) > 0.0 {
                let (w, h) = (rect.w + wider, rect.h + taller);
                let clip = clip.map(|clip| clip.rect);
                drawn.push((Rect::new(rect.x + x, rect.y + y, w, h), clip));
            }
        }
    }
    drawn
}

fn one(scene: &Scene, color: Rgba) -> Rect {
    let boxes = boxes(scene, color);
    assert_eq!(boxes.len(), 1, "{boxes:?}");
    boxes[0].0
}

fn cut(scene: &Scene, color: Rgba) -> Option<Rect> {
    boxes(scene, color)[0].1
}

fn model() -> Spring {
    Spring::new(3.0, 1.0)
}

fn drawer(height: Signal<f32>) -> Element {
    let foot = row().size(300.0, 10.0).background(INSIDE);
    let opened = column()
        .shrink(0.0)
        .height(move || height.get())
        .background(BOX)
        .animate_layout(model())
        .child(row().grow(1.0))
        .child(foot);
    let below = row().size(300.0, 30.0).shrink(0.0).background(BELOW);
    column()
        .fill()
        .child(opened)
        .child(below.animate_layout(model()))
}

#[test]
fn a_box_springs_to_the_size_layout_gives_it_and_what_is_below_goes_along() {
    let height = signal(40.0);
    let mut scene = open(drawer(height));
    assert_eq!(one(&scene, BOX), Rect::new(0.0, 0.0, 300.0, 40.0));

    height.set(200.0);
    flush(&mut scene);
    assert_eq!(one(&scene, BOX).h, 40.0, "it sets off from what it was");
    let mut last = 40.0;
    for _ in 0..12 {
        pass(&mut scene, 0.02);
        let drawn = one(&scene, BOX);
        assert_eq!([drawn.x, drawn.y, drawn.w], [0.0, 0.0, 300.0]);
        assert!(
            drawn.h > last && drawn.h < 200.0,
            "{} after {last}",
            drawn.h
        );
        assert!((one(&scene, BELOW).y - drawn.h).abs() < 0.01);
        last = drawn.h;
    }
    pass(&mut scene, 5.0);
    assert_eq!(one(&scene, BOX), Rect::new(0.0, 0.0, 300.0, 200.0));
    assert_eq!(one(&scene, BELOW).y, 200.0);
    assert!(!animation::needs_frames());
}

#[test]
fn what_is_in_a_box_is_in_its_place_and_cut_where_the_box_ends() {
    let height = signal(40.0);
    let mut scene = open(drawer(height));
    assert_eq!(cut(&scene, INSIDE), None);

    height.set(200.0);
    flush(&mut scene);
    pass(&mut scene, 0.05);
    let ends = one(&scene, BOX).h;
    assert_eq!(one(&scene, INSIDE).y, 190.0, "laid out once");
    let clip = cut(&scene, INSIDE).expect("cut on the way");
    assert_eq!([clip.x, clip.y, clip.w], [0.0, 0.0, 300.0]);
    assert!((clip.h - ends).abs() < 0.01);
    assert_eq!(cut(&scene, BOX), None, "nothing cuts the box");

    pass(&mut scene, 5.0);
    let clip = cut(&scene, INSIDE).expect("the window");
    assert_eq!(clip, Rect::new(0.0, 0.0, 300.0, 400.0));
}

#[test]
fn a_box_sent_to_another_size_on_its_way_goes_on_from_there() {
    let height = signal(40.0);
    let mut scene = open(drawer(height));
    height.set(200.0);
    flush(&mut scene);
    pass(&mut scene, 0.1);
    let before = one(&scene, BOX).h;
    height.set(60.0);
    flush(&mut scene);
    assert!((one(&scene, BOX).h - before).abs() < 0.01, "no jump");
    pass(&mut scene, 0.004);
    assert!(one(&scene, BOX).h > before, "at the speed it had");
    pass(&mut scene, 5.0);
    assert_eq!(one(&scene, BOX).h, 60.0);
}

#[test]
fn a_box_closes_to_nothing_and_opens_from_it() {
    let height = signal(80.0);
    let mut scene = open(drawer(height));
    height.set(0.0);
    flush(&mut scene);
    pass(&mut scene, 0.03);
    let drawn = one(&scene, BOX);
    assert!(drawn.h > 5.0 && drawn.h < 80.0, "{}", drawn.h);
    pass(&mut scene, 5.0);
    assert_eq!(one(&scene, BOX).h, 0.0);

    height.set(80.0);
    flush(&mut scene);
    assert_eq!(one(&scene, BOX).h, 0.0);
    pass(&mut scene, 0.03);
    assert!(one(&scene, BOX).h > 1.0);
}

#[test]
fn all_that_a_box_paints_goes_with_it() {
    let wide = signal(100.0);
    let shadow = Shadow {
        color: BELOW,
        blur: 4.0,
        offset: [0.0, 2.0],
        spread: 3.0,
    };
    let element = row()
        .height(50.0)
        .shrink(0.0)
        .width(move || wide.get())
        .background(BOX)
        .shadow(shadow)
        .border_edges(crate::Insets::all(2.0), INSIDE)
        .animate_layout(model())
        .child(row().size(10.0, 10.0).background(Rgba::BLACK));
    let mut scene = open(column().fill().align(crate::Align::Start).child(element));
    wide.set(180.0);
    flush(&mut scene);
    let (drawn, shadow) = (one(&scene, BOX), one(&scene, BELOW));
    assert_eq!([drawn.w, shadow.w], [100.0, 106.0]);
    assert_eq!(boxes(&scene, INSIDE).len(), 4);
    assert_eq!(one(&scene, Rgba::BLACK).w, 10.0, "what is in it does not");

    let order = |color| {
        let has = |id: &aratu_scene::LayerId| {
            let mut styles = scene[*id].quads.styles().iter();
            styles.any(|style| style.fill == color)
        };
        scene.order().iter().position(has)
    };
    assert!(order(BOX) < order(Rgba::BLACK), "under what is in it");
    assert_eq!(order(BOX), order(BELOW));
    let hit = scene.hit_test(95.0, 40.0).expect("the box");
    assert_eq!(Some(hit.layer), order(BOX).map(|at| scene.order()[at]));
}

#[test]
fn an_image_grows_with_its_box() {
    let wide = signal(40.0);
    let texels = vec![255; 40 * 40 * 4];
    let shown = aratu_scene::Image::new(40, 40, texels).expect("an image");
    let element = image(shown)
        .height(40.0)
        .width(move || wide.get())
        .animate_layout(model());
    let mut scene = open(column().fill().align(crate::Align::Start).child(element));
    wide.set(120.0);
    flush(&mut scene);
    pass(&mut scene, 0.05);
    let pictures = scene.layers().iter().flat_map(|layer| {
        let [wider, _] = layer.stretch();
        let shown = layer.pictures.rects().iter().filter(|rect| rect.w > 0.0);
        shown.map(move |rect| rect.w + wider)
    });
    let widths: Vec<f32> = pictures.collect();
    assert_eq!(widths.len(), 1);
    assert!(widths[0] > 41.0 && widths[0] < 119.0, "{}", widths[0]);
}

// Of the one photo that shows: its box and its image.
fn photo(scene: &Scene) -> [Rect; 2] {
    let mut shown = [Vec::new(), Vec::new()];
    for layer in scene.layers().iter().filter(|layer| layer.opacity() > 0.0) {
        let ([x, y], [wider, taller]) = (layer.offset(), layer.stretch());
        let drawn = [layer.quads.rects(), layer.pictures.rects()];
        for (shown, rects) in shown.iter_mut().zip(drawn) {
            let rects = rects.iter().filter(|rect| rect.w > 0.0);
            let drawn = |it: &Rect| Rect::new(it.x + x, it.y + y, it.w + wider, it.h + taller);
            shown.extend(rects.map(drawn));
        }
    }
    shown.map(|shown| {
        assert_eq!(shown.len(), 1, "{shown:?}");
        shown[0]
    })
}

fn expect_whole([frame, picture]: [Rect; 2]) {
    let ratio = (frame.w / 160.0).min(frame.h / 100.0);
    let (w, h) = (160.0 * ratio, 100.0 * ratio);
    let wanted = [
        (frame.w - w) / 2.0 + frame.x,
        (frame.h - h) / 2.0 + frame.y,
        w,
        h,
    ];
    let shown = [picture.x, picture.y, picture.w, picture.h];
    let mut sides = shown.iter().zip(wanted);
    let is_there = sides.all(|(shown, wanted)| (shown - wanted).abs() <= 1.01);
    assert!(is_there, "{shown:?} and not {wanted:?} in {frame:?}");
}

#[test]
fn an_image_is_whole_all_the_way_in_a_box_of_its_own_color() {
    let texels = vec![255; 160 * 100 * 4];
    let shown = aratu_scene::Image::new(160, 100, texels).expect("an image");
    let is_large = signal(false);
    let side = move |large: f32| move || if is_large.get() { large } else { 100.0 };
    let element = image(shown)
        .fit(crate::Fit::Contain)
        .shrink(0.0)
        .width(side(280.0))
        .height(side(240.0))
        .background(BOX)
        .animate_layout(model());
    let mut scene = open(column().fill().align(crate::Align::Start).child(element));
    for (wanted, last) in [(true, [280.0, 240.0]), (false, [100.0, 100.0])] {
        is_large.set(wanted);
        flush(&mut scene);
        while animation::needs_frames() {
            expect_whole(photo(&scene));
            pass(&mut scene, 0.05);
        }
        let there = Rect::new(0.0, 0.0, last[0], last[1]);
        assert_eq!(photo(&scene)[0], there);
        expect_whole(photo(&scene));
    }
    is_large.set(true);
    flush(&mut scene);
    assert!(baking::bake(&mut scene));
    let places_of = |is_it: fn(&aratu_scene::Layer) -> bool| {
        let layer = scene.layers().iter().find(|layer| is_it(layer));
        let track = layer.and_then(|layer| layer.track());
        track.expect("on a track").places().to_vec()
    };
    let of_box = places_of(|layer| !layer.quads.is_empty());
    let of_picture = places_of(|layer| !layer.pictures.is_empty());
    assert_eq!(of_box.len(), of_picture.len());
    for (frame, place) in of_box.iter().zip(&of_picture) {
        let frame = Rect::new(0.0, 0.0, 280.0 + frame.stretch[0], 240.0 + frame.stretch[1]);
        let ([x, y], [wider, taller]) = (place.offset, place.stretch);
        let shown = Rect::new(x, 32.5 + y, 280.0 + wider, 175.0 + taller);
        expect_whole([frame, shown]);
    }
}

#[test]
fn an_image_is_whole_all_the_way_from_one_box_to_another() {
    let texels = vec![255; 160 * 100 * 4];
    let shown = aratu_scene::Image::new(160, 100, texels).expect("an image");
    let shared = move |place: Rect| {
        let element = image(shown.clone())
            .fit(crate::Fit::Contain)
            .background(BOX);
        let element = element.absolute().left(place.x).top(place.y);
        let element = element.size(place.w, place.h);
        element.shared_element(|| "photo", model())
    };
    let is_open = signal(false);
    let small = Rect::new(0.0, 300.0, 80.0, 80.0);
    let large = Rect::new(10.0, 10.0, 280.0, 240.0);
    let thumbnail = shared(small);
    let view = show(move || is_open.get(), move || shared(large));
    let mut scene = open(column().fill().child(thumbnail).child(view));
    for (wanted, last) in [(true, large), (false, small)] {
        is_open.set(wanted);
        flush(&mut scene);
        assert!(animation::needs_frames());
        while animation::needs_frames() {
            expect_whole(photo(&scene));
            pass(&mut scene, 0.05);
        }
        assert_eq!(photo(&scene)[0], last);
        expect_whole(photo(&scene));
    }
}

#[test]
fn a_text_alone_is_as_large_as_it_is_at_once() {
    let words = signal(String::from("one"));
    let element = text(move || words.get()).animate_layout(model());
    let mut scene = open(column().fill().align(crate::Align::Start).child(element));
    words.set(String::from("one and another"));
    flush(&mut scene);
    assert!(!animation::needs_frames());
    assert!(scene.layers().iter().all(|layer| layer.clip().is_none()));
}

#[test]
fn what_was_hidden_is_in_its_place_at_once() {
    let hidden = signal(false);
    let element = row()
        .size(100.0, 40.0)
        .background(BOX)
        .hidden(move || hidden.get())
        .animate_layout(model());
    let root = column()
        .fill()
        .child(row().height(50.0).shrink(0.0))
        .child(element);
    let mut scene = open(root);
    for _ in 0..2 {
        hidden.set(true);
        flush(&mut scene);
        assert!(boxes(&scene, BOX).is_empty());
        hidden.set(false);
        flush(&mut scene);
        assert_eq!(one(&scene, BOX), Rect::new(0.0, 50.0, 100.0, 40.0));
        assert!(!animation::needs_frames());
    }
}

#[test]
fn what_scrolls_in_a_box_shows_as_far_as_the_box_goes() {
    let height = signal(200.0);
    let rows = (0..20).map(|_| row().height(30.0).shrink(0.0).background(INSIDE));
    let list = scroll()
        .shrink(0.0)
        .height(move || height.get())
        .background(BOX)
        .animate_layout(model())
        .children(rows);
    let mut scene = open(column().fill().child(list));
    height.set(100.0);
    flush(&mut scene);
    pass(&mut scene, 0.05);
    let ends = one(&scene, BOX).h;
    assert!(ends > 105.0);
    let clip = cut(&scene, INSIDE).expect("a scroll element cuts");
    assert!((clip.h - ends).abs() < 0.01, "{} and {ends}", clip.h);
    pass(&mut scene, 5.0);
    assert_eq!(cut(&scene, INSIDE).map(|clip| clip.h), Some(100.0));
}

#[test]
fn content_that_leaves_is_covered_as_its_box_closes() {
    let opened = signal(true);
    let more = move || {
        let more = row().size(300.0, 100.0).background(INSIDE);
        more.transition(Transition::still().spring(model()))
    };
    let element = column()
        .shrink(0.0)
        .background(BOX)
        .animate_layout(model())
        .child(row().height(40.0).shrink(0.0))
        .child(show(move || opened.get(), more));
    let mut scene = open(column().fill().child(element));
    assert_eq!(one(&scene, BOX).h, 140.0);
    opened.set(false);
    flush(&mut scene);
    pass(&mut scene, 0.05);
    let ends = one(&scene, BOX).h;
    assert!(ends > 45.0 && ends < 139.0);
    assert_eq!(one(&scene, INSIDE).y, 40.0, "where it was");
    let clip = cut(&scene, INSIDE).expect("cut");
    assert!((clip.y + clip.h - ends).abs() < 0.01);
    pass(&mut scene, 5.0);
    flush(&mut scene);
    assert!(boxes(&scene, INSIDE).is_empty());
}

#[test]
fn the_way_to_a_size_is_told_to_the_scene_at_once() {
    let height = signal(40.0);
    let mut scene = open(drawer(height));
    height.set(200.0);
    flush(&mut scene);
    assert!(baking::bake(&mut scene));
    let tracks = scene.layers().iter().filter_map(|layer| layer.track());
    let tracks: Vec<_> = tracks.collect();
    assert_eq!(tracks.len(), 3, "the box, what is in it and what is below");
    let stretched = |place: &Placement| place.stretch != [0.0; 2];
    let of_box = tracks
        .iter()
        .filter(|track| track.places().iter().any(stretched));
    assert_eq!(of_box.count(), 1);
    for track in &tracks {
        let cut = track.places().iter().filter(|place| place.clip.is_some());
        let cut = cut.count();
        assert!(cut == 0 || cut == track.places().len(), "cut all the way");
        assert_eq!(track.last().stretch, [0.0; 2]);
    }
    assert!(!animation::needs_frames(), "no frame is needed");

    height.set(40.0);
    flush(&mut scene);
    assert!(animation::needs_frames(), "it turns back where it is");
    pass(&mut scene, 5.0);
    assert_eq!(one(&scene, BOX).h, 40.0);
}

fn page_at_its_end(height: Signal<f32>, position: Signal<f64>) -> Scene {
    let boxes = (0..8).map(|at| {
        let boxed = row().shrink(0.0).animate_layout(model());
        match at {
            5 => boxed.height(move || height.get()).background(BOX),
            _ => boxed.height(100.0).background(BELOW),
        }
    });
    let mut scene = open(scroll().fill().position(position).children(boxes));
    position.set(10_000.0);
    flush(&mut scene);
    scene
}

#[test]
fn a_page_at_its_end_goes_along_when_a_box_in_it_closes() {
    let (height, position) = (signal(180.0), signal(0.0));
    let mut scene = page_at_its_end(height, position);
    assert_eq!(position.get(), 480.0);
    let tops = |scene: &Scene| -> Vec<f32> {
        let boxes = boxes(scene, BELOW).into_iter();
        boxes.map(|(rect, _)| rect.y).collect()
    };
    let before = tops(&scene);
    assert_eq!(before[5..], [200.0, 300.0], "the two after the box");

    height.set(60.0);
    flush(&mut scene);
    assert_eq!(position.get(), 360.0, "where the end is now");
    assert_eq!(tops(&scene), before, "it sets off from where it was");
    let mut last = before[4];
    for _ in 0..10 {
        pass(&mut scene, 0.02);
        let now = tops(&scene);
        assert!(
            now[5..]
                .iter()
                .zip(&before[5..])
                .all(|(a, b)| (a - b).abs() <= 1.0)
        );
        assert!(now[4] > last, "what is above comes down");
        last = now[4];
    }
    pass(&mut scene, 5.0);
    assert_eq!(tops(&scene)[4..], [40.0, 200.0, 300.0]);
    assert!(!animation::needs_frames());

    height.set(180.0);
    flush(&mut scene);
    pass(&mut scene, 5.0);
    position.set(10_000.0);
    flush(&mut scene);
    height.set(60.0);
    flush(&mut scene);
    assert!(
        baking::bake(&mut scene),
        "the scene is told the way of the page too"
    );
    let ways = scene
        .layers()
        .iter()
        .filter(|layer| layer.track().is_some());
    assert!(ways.count() >= 6);
}

#[test]
fn a_page_that_does_not_reach_its_end_stays_when_a_box_in_it_closes() {
    let (height, position) = (signal(180.0), signal(0.0));
    let mut scene = page_at_its_end(height, position);
    position.set(200.0);
    flush(&mut scene);
    height.set(60.0);
    flush(&mut scene);
    pass(&mut scene, 0.05);
    assert_eq!(position.get(), 200.0);
    assert_eq!(boxes(&scene, BELOW)[2].0.y, 0.0);
}

fn folding_rows(items: Signal<Vec<u32>>) -> Element {
    let fold = Transition::still().height_fraction(0.0).spring(model());
    let build = move |id: u32| {
        let color = if id == 2 { BOX } else { BELOW };
        let mark = row().size(300.0, 10.0).background(INSIDE);
        let marks = (id == 2).then_some(mark);
        let row = column().height(60.0).shrink(0.0).background(color);
        let row = row.child(crate::row().grow(1.0)).children(marks);
        row.animate_layout(model()).transition(fold)
    };
    column().fill().each(move || items.get(), |id| *id, build)
}

fn assert_folds(scene: &mut Scene, grows: bool) {
    let mut last = one(scene, BOX).h;
    assert_eq!(last, if grows { 0.0 } else { 60.0 }, "as it was before");
    for _ in 0..12 {
        pass(scene, 0.02);
        let drawn = one(scene, BOX);
        assert_eq!([drawn.y, drawn.w], [60.0, 300.0]);
        assert_eq!(drawn.h > last, grows, "{} after {last}", drawn.h);
        let next = boxes(scene, BELOW).last().expect("the row below").0;
        let edge = drawn.y + drawn.h;
        assert!((next.y - edge).abs() < 0.01, "{} and {edge}", next.y);
        let clip = cut(scene, INSIDE).expect("cut on the way");
        assert!((clip.y + clip.h - edge).abs() < 0.01, "{clip:?}");
        assert_eq!(one(scene, INSIDE).y, 110.0, "laid out once");
        last = drawn.h;
    }
    pass(scene, 5.0);
}

#[test]
fn a_row_that_leaves_closes_in_step_with_the_ones_that_move_up() {
    let items = signal(vec![1, 2, 3]);
    let mut scene = open(folding_rows(items));
    items.set(vec![1, 3]);
    flush(&mut scene);
    assert_folds(&mut scene, false);
    assert_eq!(boxes(&scene, BOX), []);
    assert_eq!(boxes(&scene, BELOW)[1].0.y, 60.0);
    assert!(!animation::needs_frames());
}

#[test]
fn a_row_that_comes_opens_in_step_with_the_ones_that_make_room() {
    let items = signal(vec![1, 3]);
    let mut scene = open(folding_rows(items));
    items.set(vec![1, 2, 3]);
    flush(&mut scene);
    assert_folds(&mut scene, true);
    assert_eq!(one(&scene, BOX), Rect::new(0.0, 60.0, 300.0, 60.0));
    assert_eq!(boxes(&scene, BELOW)[1].0.y, 120.0);
    assert!(!animation::needs_frames());
}

#[test]
fn a_row_that_closes_is_told_to_the_scene_at_once() {
    let items = signal(vec![1, 2, 3]);
    let mut scene = open(folding_rows(items));
    items.set(vec![1, 3]);
    flush(&mut scene);
    assert!(baking::bake(&mut scene));
    let after = std::time::Duration::from_millis(100);
    let heights = scene.layers().iter().filter_map(|layer| {
        let track = layer.track()?;
        let place = track.at(track.start() + after);
        let drawn = layer.quads.styles().iter().any(|style| style.fill == BOX);
        drawn.then_some(60.0 + place.stretch[1])
    });
    let heights: Vec<f32> = heights.collect();
    assert_eq!(heights.len(), 1);
    assert!(heights[0] > 1.0 && heights[0] < 59.0, "{heights:?}");
    baking::unbake();
    pass(&mut scene, 5.0);
    assert_eq!(boxes(&scene, BOX), []);
}
