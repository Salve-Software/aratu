//! What is drawn anew beside what only moves, by one signal: the compositor plays it all for as long as the
//! drawing stays as it is.

use std::cell::Cell;
use std::rc::Rc;

use aratu_scene::{OutlineStep, ShapeKind, ShapeStep, ShapeTrack, Track};
use aratu_vector::{Affine, Drawing, Gradient, Item, Paint, Shader, Shape, Stroke, parse_path};

use crate::canvas::Sketch;
use crate::host::baking::drawings::DRAWS_SHAPES;
use crate::{
    Curve, Element, Headless, ImageSource, Rgba, Signal, animate, animation, column, image, repeat,
    row, show, signal,
};

const RED: Rgba = Rgba::rgb(255, 0, 0);
const BLUE: [u8; 4] = [0, 0, 255, 255];
const FRAME: f64 = 1.0 / 120.0;

fn shape(paint: Paint, height: f32) -> Shape {
    let mut steps = Vec::new();
    parse_path("M0 0H10V1H0Z", &mut steps);
    Shape {
        steps,
        map: Affine([1.0, 0.0, 0.0, height, 0.0, 0.0]),
        stroke: None,
        even_odd: false,
        paint,
        opacity: 1.0,
    }
}

fn sketch_of(shapes: Vec<Shape>) -> Sketch {
    let blue = Gradient {
        shader: Shader::Solid([0.0, 0.0, 1.0, 1.0]),
        map: Affine::default(),
        of_box: false,
    };
    let drawing = Drawing {
        size: [10.0, 40.0],
        items: shapes.into_iter().map(Item::Shape).collect(),
        gradients: vec![blue],
        ..Drawing::default()
    };
    Sketch::drawn(drawing, [10.0, 40.0])
}

fn bar_in(paint: Paint, height: f32) -> Sketch {
    sketch_of(vec![shape(paint, height)])
}

fn bar(height: f32) -> Sketch {
    bar_in(Paint::Color([0, 0, 255]), height)
}

// A bar that is a point high until `time` is so far, and then grows by 60 points for each unit.
fn growing(time: Signal<f32>, from: f32, draws: &Rc<Cell<u32>>) -> Element {
    let height = move || 1.0 + 60.0 * (time.get() - from).max(0.0);
    let (shown, draws) = (Rc::new(Cell::new(0.0)), Rc::clone(draws));
    let last = Rc::clone(&shown);
    let source = move || {
        shown.set(height());
        draws.set(draws.get() + 1);
        ImageSource::Drawing(bar(height()))
    };
    let bar = image(source).alike_while(move || height() == last.get());
    bar.size(10.0, 40.0)
}

fn sliding(time: Signal<f32>) -> Element {
    let card = row().size(20.0, 20.0).background(RED);
    card.offset(move || [time.get() * 60.0, 0.0])
}

struct Page {
    app: Headless,
    time: Signal<f32>,
    draws: Rc<Cell<u32>>,
}

fn page(from: f32) -> Page {
    let (time, draws) = (signal(0.0), Rc::new(Cell::new(0)));
    let drawn = Rc::clone(&draws);
    let app = Headless::new(80.0, 60.0, 1.0, move || {
        let bar = growing(time, from, &drawn);
        column().fill().child(sliding(time)).child(bar)
    });
    Page { app, time, draws }
}

impl Page {
    // Where the card begins, and how far down the bar goes.
    fn seen(&mut self) -> [usize; 2] {
        let picture = self.app.picture();
        let texel = |x: usize, y: usize| {
            let at = (y * picture.width() as usize + x) * 4;
            <[u8; 4]>::try_from(&picture.pixels()[at..at + 4]).expect("four channels")
        };
        let card = (0..80).position(|x| texel(x, 10) == RED.0);
        let bar = (20..60).take_while(|y| texel(5, *y) == BLUE).count();
        [card.expect("the card"), bar]
    }
}

#[test]
fn the_app_sleeps_until_the_drawing_changes_and_then_all_goes_on_in_step() {
    let mut page = page(0.5);
    animate(page.time, 1.0, (2.0, Curve::LINEAR));
    assert!(!page.app.needs_frames(), "for now it only moves");
    page.app.play(0.75);
    let drawn = page.draws.get();
    assert!(drawn <= 3, "{drawn} times before the compositor took over");
    assert!(!animation::needs_frames());
    let [card, bar] = page.seen();
    assert!((22..=23).contains(&card), "{card}");
    assert_eq!(bar, 1);

    page.app.play(0.75);
    assert!(animation::needs_frames(), "the bar grows");
    let [card, bar] = page.seen();
    assert!((44..=45).contains(&card), "{card}");
    assert!((15..=16).contains(&bar), "{bar}");
    let drawn = page.draws.get();
    assert!((50..=75).contains(&drawn), "{drawn} for half a second");
    page.app.play(1.0);
    assert_eq!(page.seen(), [60, 31]);
}

#[test]
fn a_loop_sleeps_as_long_as_it_can_in_each_turn() {
    let mut page = page(0.5);
    repeat(page.time, 1.0, 3.0);
    let mut asleep = Vec::new();
    for _ in 0..90 {
        page.app.play(0.1);
        asleep.push(!animation::needs_frames());
    }
    let turn = &asleep[30..60];
    assert_eq!(&asleep[60..90], turn, "every turn is as the one before");
    let count = turn.iter().filter(|is_asleep| **is_asleep).count();
    assert!((12..=16).contains(&count), "{turn:?}");
}

#[test]
fn a_loop_that_draws_nothing_anew_is_sent_once() {
    let mut page = page(2.0);
    repeat(page.time, 1.0, 1.0);
    page.app.play(20.0);
    assert!(page.draws.get() <= 3, "{}", page.draws.get());
    let track = |app: &Headless| {
        let mut layers = app.scene().layers().iter();
        layers.find_map(|layer| layer.track().cloned())
    };
    let sent = track(&page.app).expect("a track");
    assert!(sent.repeats());
    page.app.play(20.0);
    let later = track(&page.app).expect("a track");
    assert!(later.is_same(&sent));
}

#[test]
fn a_drawing_alone_does_not_hold_back_what_others_move() {
    let (time, away) = (signal(0.0), signal(0.0));
    let draws = Rc::new(Cell::new(0));
    let drawn = Rc::clone(&draws);
    let mut app = Headless::new(80.0, 60.0, 1.0, move || {
        let bar = growing(time, 0.0, &drawn);
        column().fill().child(sliding(away)).child(bar)
    });
    animate(time, 1.0, (4.0, Curve::LINEAR));
    animate(away, 1.0, (1.0, Curve::LINEAR));
    app.play(0.5);
    let is_played = |app: &Headless| {
        let mut layers = app.scene().layers().iter();
        layers.any(|layer| layer.track().is_some())
    };
    assert!(is_played(&app), "the compositor moves the card");
    assert!(animation::needs_frames(), "the app draws the bar");
    assert!(draws.get() > 50, "{}", draws.get());
}

#[test]
fn a_drawing_alone_costs_no_frame_while_it_rests() {
    let (time, draws) = (signal(0.0), Rc::new(Cell::new(0)));
    let drawn = Rc::clone(&draws);
    let mut app = Headless::new(80.0, 60.0, 1.0, move || {
        column().fill().child(growing(time, 0.5, &drawn))
    });
    animate(time, 1.0, (1.0, Curve::LINEAR));
    app.play(FRAME);
    assert!(!animation::needs_frames());
    app.play(0.75);
    assert!(animation::needs_frames());
    app.play(1.0);
    assert_eq!((time.get(), animation::needs_frames()), (1.0, false));
}

struct AsOnAnIphone;

impl AsOnAnIphone {
    fn begin() -> Self {
        DRAWS_SHAPES.set(true);
        Self
    }
}

impl Drop for AsOnAnIphone {
    fn drop(&mut self) {
        DRAWS_SHAPES.set(false);
    }
}

// A page with a bar that is so high at once, which grows from half of the time on.
fn page_with(paint: Paint) -> Page {
    let (time, draws) = (signal(0.0), Rc::new(Cell::new(0)));
    let drawn = Rc::clone(&draws);
    let app = Headless::new(80.0, 60.0, 1.0, move || {
        let height = move || 1.0 + 60.0 * (time.get() - 0.5_f32).max(0.0);
        let shown = Rc::new(Cell::new(0.0));
        let last = Rc::clone(&shown);
        let source = move || {
            shown.set(height());
            drawn.set(drawn.get() + 1);
            ImageSource::Drawing(bar_in(paint, height()))
        };
        let bar = image(source).alike_while(move || height() == last.get());
        let bar = bar.size(10.0, 40.0).mapped([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
        column().fill().child(sliding(time)).child(bar)
    });
    Page { app, time, draws }
}

fn shapes_of(app: &Headless) -> Vec<ShapeTrack> {
    let mut layers = app.scene().layers().iter();
    let shapes = layers.find_map(|layer| Some(layer.track()?.shapes()?.shapes.clone()));
    shapes.unwrap_or_default()
}

fn shapes_without_a_track(app: &Headless) -> Vec<ShapeTrack> {
    let mut layers = app.scene().layers().iter();
    let own = layers.find_map(|layer| {
        let is_played = layer.track().and_then(Track::shapes).is_some();
        layer.shapes().filter(|_| !is_played)
    });
    own.map_or_else(Vec::new, |own| own.shapes.clone())
}

fn height_of(step: &ShapeStep) -> f32 {
    let far = step.outline.iter().map(|step| match step {
        OutlineStep::Move(to) | OutlineStep::Line(to) => to[1],
        OutlineStep::Cubic(points) => points[2][1],
        OutlineStep::Close => 0.0,
    });
    far.fold(0.0, f32::max)
}

#[test]
fn plain_shapes_go_to_the_compositor_and_the_app_sleeps_while_they_change() {
    let _phone = AsOnAnIphone::begin();
    let mut page = page_with(Paint::Color([0, 0, 255]));
    assert!(page.app.scene().images.is_empty(), "no picture is painted");
    assert_eq!(shapes_without_a_track(&page.app).len(), 1);
    animate(page.time, 1.0, (2.0, Curve::LINEAR));
    page.app.play(0.1);
    let shapes = shapes_of(&page.app);
    let [shape] = &shapes[..] else {
        panic!("{} shapes", shapes.len());
    };
    assert_eq!(shape.steps[0].color, Rgba::rgb(0, 0, 255));
    for (step, height) in [(10, 1.0), (119, 1.0), (180, 16.0), (239, 30.75)] {
        let shown = height_of(&shape.steps[step]);
        assert!((shown - height).abs() < 0.3, "{shown} at step {step}");
    }
    let drawn = page.draws.get();
    page.app.play(1.5);
    assert!(!animation::needs_frames(), "also while the bar grows");
    assert_eq!(page.draws.get(), drawn);
    page.app.play(0.5);
    assert_eq!(page.seen(), [60, 0]);
    assert!(shapes_of(&page.app).is_empty());
    let [shape] = &shapes_without_a_track(&page.app)[..] else {
        panic!("a shape");
    };
    assert_eq!(height_of(&shape.steps[0]), 31.0);
    assert!(page.app.scene().images.is_empty());
}

#[test]
fn a_shape_that_shows_for_some_of_the_steps_goes_to_the_compositor_too() {
    let _phone = AsOnAnIphone::begin();
    let time = signal(0.0);
    let mut app = Headless::new(80.0, 60.0, 1.0, move || {
        let source = move || {
            let fill = shape(Paint::Color([0, 0, 255]), 9.0);
            let line = Shape {
                stroke: Some(Stroke::new(1.0)),
                map: Affine::default(),
                ..fill.clone()
            };
            let has_line = time.get() > 0.5_f32;
            let behind = has_line.then_some(line).into_iter();
            ImageSource::Drawing(sketch_of(behind.chain([fill]).collect()))
        };
        let drawing = image(source).alike_while(|| false).size(10.0, 40.0);
        column().child(drawing.mapped([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]))
    });
    animate(time, 1.0, (1.0, Curve::LINEAR));
    app.play(0.1);
    assert!(!animation::needs_frames());
    let shapes = shapes_of(&app);
    let is_line = |shape: &ShapeTrack| matches!(shape.kind, ShapeKind::Line { .. });
    assert_eq!(
        shapes.iter().map(is_line).collect::<Vec<_>>(),
        [true, false]
    );
    let shows = |step: usize| {
        let steps = shapes.iter().map(|shape| &shape.steps[step]);
        steps.map(|step| height_of(step) > 0.0).collect::<Vec<_>>()
    };
    assert_eq!([shows(30), shows(90)], [[false, true], [true, true]]);
}

#[test]
fn what_would_take_too_long_to_read_ahead_is_drawn_in_frames() {
    let _phone = AsOnAnIphone::begin();
    let is_asleep_with = |bars: usize| {
        let (time, draws) = (signal(0.0), Rc::new(Cell::new(0)));
        let drawn = Rc::clone(&draws);
        let mut app = Headless::new(80.0, 60.0, 1.0, move || {
            let bars = (0..bars).map(|_| {
                let bar = growing(time, 0.0, &drawn);
                bar.mapped([1.0, 0.0, 0.0, 1.0, 0.0, 0.0])
            });
            row().children(bars)
        });
        repeat(time, 1.0, 1.0);
        app.play(0.5);
        !animation::needs_frames()
    };
    assert!(is_asleep_with(3));
    assert!(!is_asleep_with(40), "121 steps of each");
}

#[test]
fn a_loop_of_plain_shapes_is_sent_once() {
    let _phone = AsOnAnIphone::begin();
    let mut page = page_with(Paint::Color([0, 0, 255]));
    repeat(page.time, 1.0, 1.0);
    page.app.play(1.5);
    let drawn = page.draws.get();
    page.app.play(30.0);
    assert_eq!(
        (page.draws.get(), animation::needs_frames()),
        (drawn, false)
    );
    assert_eq!(shapes_of(&page.app)[0].steps.len(), 121);
}

#[test]
fn shapes_are_where_they_showed_when_a_finger_goes_down() {
    let _phone = AsOnAnIphone::begin();
    let mut page = page_with(Paint::Color([0, 0, 255]));
    animate(page.time, 1.0, (2.0, Curve::LINEAR));
    page.app.play(1.5);
    assert!(!shapes_of(&page.app).is_empty());
    page.app.take_back();
    assert!(shapes_of(&page.app).is_empty());
    let shown = height_of(&shapes_without_a_track(&page.app)[0].steps[0]);
    assert!((shown - 16.0).abs() < 0.3, "{shown}");
}

#[test]
fn a_system_that_stops_to_draw_shapes_gets_pictures() {
    let phone = AsOnAnIphone::begin();
    let mut page = page_with(Paint::Color([0, 0, 255]));
    animate(page.time, 1.0, (2.0, Curve::LINEAR));
    page.app.play(1.5);
    drop(phone);
    page.app.take_back();
    let [card, bar] = page.seen();
    assert!((44..=45).contains(&card) && (15..=16).contains(&bar));
    assert!(shapes_of(&page.app).is_empty());
    assert!(shapes_without_a_track(&page.app).is_empty());
}

#[test]
fn shapes_are_taken_back_when_their_drawing_changes_for_another_reason() {
    let _phone = AsOnAnIphone::begin();
    let (time, is_red) = (signal(0.0), signal(false));
    let mut app = Headless::new(80.0, 60.0, 1.0, move || {
        let color = move || {
            if is_red.get() {
                [255, 0, 0]
            } else {
                [0, 0, 255]
            }
        };
        let source = move || {
            let paint = Paint::Color(color());
            ImageSource::Drawing(bar_in(paint, 1.0 + 30.0 * time.get()))
        };
        let bar = image(source).alike_while(|| false).size(10.0, 40.0);
        column().child(bar.mapped([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]))
    });
    repeat(time, 1.0, 1.0);
    app.play(2.5);
    let color_of = |app: &Headless| shapes_of(app)[0].steps[0].color;
    assert_eq!(color_of(&app), Rgba::rgb(0, 0, 255));
    is_red.set(true);
    app.end_call();
    assert!(shapes_of(&app).is_empty());
    let now = shapes_without_a_track(&app)[0].steps[0].color;
    assert_eq!(now, RED, "at once");
    app.play(0.1);
    assert_eq!(color_of(&app), RED);
    assert!(!animation::needs_frames());
}

#[test]
fn what_is_no_plain_shape_is_drawn_by_the_app() {
    let _phone = AsOnAnIphone::begin();
    let mut page = page_with(Paint::Gradient(0));
    animate(page.time, 1.0, (2.0, Curve::LINEAR));
    page.app.play(0.5);
    assert!(!animation::needs_frames(), "for now it only moves");
    assert!(shapes_of(&page.app).is_empty());
    page.app.play(1.0);
    assert!(animation::needs_frames(), "the bar grows");
    let [_, bar] = page.seen();
    assert!((15..=16).contains(&bar), "{bar}");
}

#[test]
fn a_drawing_that_gets_a_gradient_on_the_way_stays_on_frames() {
    let _phone = AsOnAnIphone::begin();
    let (time, draws) = (signal(0.0), Rc::new(Cell::new(0)));
    let app = Headless::new(80.0, 60.0, 1.0, move || {
        let source = move || {
            let is_plain = time.get() < 0.5_f32;
            let paint = if is_plain {
                Paint::Color([0, 0, 255])
            } else {
                Paint::Gradient(0)
            };
            ImageSource::Drawing(bar_in(paint, 1.0 + 30.0 * time.get()))
        };
        let bar = image(source).alike_while(|| false).size(10.0, 40.0);
        let bar = bar.mapped([1.0, 0.0, 0.0, 1.0, 0.0, 0.0]);
        column().fill().child(sliding(time)).child(bar)
    });
    let mut page = Page { app, time, draws };
    animate(time, 1.0, (2.0, Curve::LINEAR));
    page.app.play(0.5);
    assert!(animation::needs_frames());
    assert!(shapes_of(&page.app).is_empty());
    let [card, _] = page.seen();
    assert!((14..=16).contains(&card), "{card}");
    let shown = height_of(&shapes_without_a_track(&page.app)[0].steps[0]);
    assert!((shown - 8.5).abs() < 0.5, "{shown}");
    page.app.play(1.0);
    let [card, bar] = page.seen();
    assert!((44..=46).contains(&card), "{card}");
    assert!((22..=24).contains(&bar), "{bar}");
    assert!(shapes_without_a_track(&page.app).is_empty());
}

#[test]
fn an_element_takes_what_it_was_asked_with_it() {
    let (is_shown, held) = (signal(true), Rc::new(()));
    let asked = Rc::clone(&held);
    let mut app = Headless::new(80.0, 60.0, 1.0, move || {
        let drawing = move || {
            let held = Rc::clone(&asked);
            let source = || ImageSource::Drawing(bar(9.0));
            image(source).alike_while(move || Rc::strong_count(&held) > 0)
        };
        column().child(show(is_shown, drawing))
    });
    assert_eq!(Rc::strong_count(&held), 3);
    is_shown.set(false);
    app.settle();
    assert_eq!(
        Rc::strong_count(&held),
        2,
        "only what makes another is left"
    );
}
