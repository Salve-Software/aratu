//! Animations in an app: what is on the screen, when the app has to draw, and what it hears.

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use aratu_ui::net::{Response, respond_with};
use aratu_ui::{
    Element, Headless, Image, Preferences, Rgba, Signal, column, element_ref, row, scroll, show,
    signal,
};

use super::{PLAYED, painted_whole};
use crate::read::read;
use crate::{Lottie, LottieFile, LottieSource, lottie};

const SIDE: f32 = 40.0;
const RED: [u8; 3] = [255, 0, 0];
const BLUE: [u8; 3] = [0, 0, 255];
const WHITE: [u8; 3] = [255; 3];
const LINEAR: &str = r#""o":{"x":[0],"y":[0]},"i":{"x":[1],"y":[1]}"#;

fn keys(name: &str, all: &[(u32, &str)]) -> String {
    let keys = all.iter();
    let keys = keys.map(|(time, value)| format!(r#"{{"t":{time},"s":{value},{LINEAR}}}"#));
    let keys: Vec<_> = keys.collect();
    format!(r#""{name}":{{"a":1,"k":[{}]}}"#, keys.join(","))
}

fn square(name: &str, color: &str, side: u32) -> String {
    let half = side as f32 / 2.0;
    format!(
        r#"{{"ty":"gr","nm":"{name}","it":[{{"ty":"rc","p":{{"a":0,"k":[{half},{half}]}},"s":{{"a":0,"k":[{side},{side}]}},"r":{{"a":0,"k":0}}}},{{"ty":"fl","nm":"Paint","c":{{"a":0,"k":{color}}},"o":{{"a":0,"k":100}}}},{{"ty":"tr"}}]}}"#
    )
}

fn layer(name: &str, motion: &str, shapes: &str) -> String {
    format!(r#"{{"ty":4,"nm":"{name}","ip":0,"op":60,"ks":{{{motion}}},"shapes":[{shapes}]}}"#)
}

fn file_of_a_second(layers: &[String]) -> String {
    let marks = r#"[{"cm":"open","tm":0,"dr":20},{"cm":"close","tm":40,"dr":20}]"#;
    format!(
        r#"{{"w":40,"h":40,"fr":60,"ip":0,"op":60,"markers":{marks},"layers":[{}]}}"#,
        layers.join(",")
    )
}

fn red_sways_over_blue() -> String {
    let way = keys("p", &[(0, "[0,10]"), (30, "[30,10]"), (60, "[0,10]")]);
    file_of_a_second(&[
        layer("Boat", &way, &square("Hull", "[1,0,0]", 10)),
        layer(
            "Sea",
            r#""p":{"a":0,"k":[0,20]}"#,
            &square("Water", "[0,0,1]", 20),
        ),
    ])
}

fn red_grows_for_half_of_the_time() -> String {
    let side = keys("s", &[(0, "[0,0]"), (30, "[40,40]")]);
    let shape = format!(
        r#"{{"ty":"rc","p":{{"a":0,"k":[20,20]}},{side},"r":{{"a":0,"k":0}}}},{{"ty":"fl","c":{{"a":0,"k":[1,0,0]}},"o":{{"a":0,"k":100}}}}"#
    );
    file_of_a_second(&[layer("Sail", "", &shape)])
}

fn source(file: String) -> LottieSource {
    Arc::<[u8]>::from(file.into_bytes()).into()
}

fn app_with(root: impl FnOnce() -> Element + 'static) -> Headless {
    let mut app = Headless::new(120.0, 120.0, 2.0, root);
    app.set_background(Rgba::WHITE);
    app
}

fn alone(animation: Lottie) -> Headless {
    let element = Element::from(animation);
    app_with(move || column().fill().align(aratu_ui::Align::Start).child(element))
}

fn color_at(picture: &Image, [x, y]: [f32; 2]) -> [u8; 3] {
    let [x, y] = [x, y].map(|at| (at * 2.0) as usize);
    let at = (y * picture.width() as usize + x) * 4;
    let texel = &picture.pixels()[at..at + 3];
    texel.try_into().expect("three channels")
}

fn at(app: &mut Headless, place: [f32; 2]) -> [u8; 3] {
    color_at(&app.picture(), place)
}

fn left_of_red(app: &mut Headless) -> f32 {
    let picture = app.picture();
    let place = |step: usize| step as f32 / 2.0;
    let found = (0..240).find(|step| color_at(&picture, [place(*step), 15.0]) == RED);
    found.map_or(f32::NAN, place)
}

fn is_near(one: f32, other: f32) -> bool {
    (one - other).abs() <= 1.0
}

#[test]
fn it_is_as_large_as_its_file_says_and_plays_once() {
    let ends = Rc::new(Cell::new(0));
    let told = Rc::clone(&ends);
    let mut app =
        alone(lottie(source(red_sways_over_blue())).on_end(move || told.set(told.get() + 1)));
    assert_eq!(at(&mut app, [10.0, 30.0]), BLUE);
    assert_eq!(at(&mut app, [30.0, 30.0]), WHITE);
    assert!(is_near(left_of_red(&mut app), 0.0));
    app.advance(0.25);
    assert!(
        is_near(left_of_red(&mut app), 15.0),
        "{}",
        left_of_red(&mut app)
    );
    app.advance(0.25);
    assert!(
        is_near(left_of_red(&mut app), 30.0),
        "{}",
        left_of_red(&mut app)
    );
    assert_eq!(ends.get(), 0);
    app.settle();
    assert!(
        is_near(left_of_red(&mut app), 0.0),
        "{}",
        left_of_red(&mut app)
    );
    assert_eq!((ends.get(), app.needs_frames()), (1, false));
}

#[test]
fn layers_that_look_the_same_share_a_picture() {
    let boat = |name: &str, from: u32, to: u32| {
        let ends = [from, to].map(|x| format!("[{x},{from}]"));
        let way = keys("p", &[(0, &ends[0]), (60, &ends[1])]);
        layer(name, &way, &square("Hull", "[1,0,0]", 10))
    };
    let boats = file_of_a_second(&[boat("One", 0, 10), boat("Other", 30, 20)]);
    let mut app = alone(lottie(source(boats)).looping());
    app.advance(0.5);
    assert_eq!(app.scene().images.len(), 1);
    let picture = app.picture();
    let boats = [[10.0, 5.0], [30.0, 35.0]].map(|place| color_at(&picture, place));
    assert_eq!(boats, [RED; 2]);
    assert_eq!(color_at(&picture, [20.0, 20.0]), WHITE);
}

#[test]
fn what_only_moves_needs_no_frame_of_the_app_and_what_is_over_nothing() {
    let mut app = alone(lottie(source(red_sways_over_blue())).looping());
    app.advance(0.1);
    assert!(!app.needs_frames(), "the compositor moves it");
    assert!(app.scene().images.len() >= 2, "a picture for each square");
    let mut app = alone(lottie(source(red_grows_for_half_of_the_time())));
    app.advance(0.1);
    assert!(app.needs_frames(), "the square is filled anew");
    app.advance(0.6);
    assert!(!app.needs_frames(), "it stays as it is until the end");
    app.settle();
    assert!(!app.needs_frames());
    assert_eq!(app.scene().images.len(), 1, "a single picture is left");
}

#[test]
fn every_moment_is_as_the_whole_drawn_at_once() {
    for file in [red_sways_over_blue(), red_grows_for_half_of_the_time()] {
        let movie = Arc::new(read(file.as_bytes()).expect("a movie"));
        let mut app = alone(lottie(source(file)));
        for step in 1..10_u32 {
            app.advance(0.1);
            let time = (step as f32 * 6.0).min(PLAYED[1]);
            let whole = painted_whole(Arc::clone(&movie), time);
            let shown = app.picture();
            for (x, y) in (0..40).flat_map(|y| (0..40).map(move |x| (x, y))) {
                let [red, green, blue, alpha] = whole.at([x, y]);
                if ![0, 255].contains(&alpha) {
                    continue;
                }
                let expected = [red, green, blue].map(|channel| channel + (255 - alpha));
                let place = [x as f32 + 0.5, y as f32 + 0.5];
                let is_inside = (0..40).contains(&x) && x > 0 && whole.at([x - 1, y])[3] == alpha;
                if is_inside && whole.at([(x + 1).min(39), y])[3] == alpha {
                    let shown = color_at(&shown, place);
                    assert_eq!(shown, expected, "at {x} {y}, frame {time}");
                }
            }
        }
    }
}

#[test]
fn nothing_shows_beyond_the_edges_of_the_movie() {
    let way = keys("p", &[(0, "[-20,10]"), (60, "[80,10]")]);
    let boat = layer("Boat", &way, &square("Hull", "[1,0,0]", 10));
    let bay =
        r#"{"ty":0,"refId":"bay","ip":0,"op":60,"w":40,"h":40,"ks":{"p":{"a":0,"k":[20,0]}}}"#;
    let assets = format!(r#""assets":[{{"id":"bay","layers":[{boat}]}}],"markers""#);
    let in_a_bay = file_of_a_second(&[bay.into()]).replace(r#""markers""#, &assets);
    for (file, left) in [(file_of_a_second(&[boat]), 0.0), (in_a_bay, 20.0)] {
        let animation = |part: f32| lottie(source(file.clone())).progress(part);
        let red_from_to = |part: f32| {
            let shown = Element::from(animation(part));
            let mut app = app_with(move || column().fill().padding(40.0).child(shown));
            let picture = app.picture();
            let is_red = |x: &u16| color_at(&picture, [f32::from(*x), 55.5]) == RED;
            let red: Vec<_> = (0..120).filter(is_red).collect();
            [red.first(), red.last()].map(|at| at.map(|x| f32::from(*x) - 40.0))
        };
        assert_eq!(red_from_to(0.15), [Some(left), Some(left + 4.0)]);
        let end = 0.55 - left / 100.0;
        assert_eq!(red_from_to(end), [Some(35.0), Some(39.0)]);
    }
}

#[test]
fn it_goes_faster_backwards_and_between_two_marks() {
    let place_after = |animation: Lottie, seconds: f64| {
        let mut app = alone(animation);
        app.advance(seconds);
        left_of_red(&mut app)
    };
    let boat = || lottie(source(red_sways_over_blue()));
    assert!(is_near(place_after(boat().speed(2.0), 0.125), 15.0));
    assert!(is_near(place_after(boat().speed(-1.0), 0.25), 15.0));
    let opening = place_after(boat().between("open", "open"), 2.0);
    assert!(is_near(opening, 20.0), "{opening} where the mark ends");
    let closing = place_after(boat().between("close", "close"), 0.0);
    assert!(is_near(closing, 20.0), "{closing} where the mark begins");
    let looping = place_after(boat().looping(), 1.25);
    assert!(is_near(looping, 15.0), "{looping}");
    let still = place_after(boat().speed(0.0), 1.0);
    assert!(is_near(still, 0.0), "{still}");
}

#[test]
fn it_stands_still_while_the_app_says_so_and_plays_once_more() {
    let (is_playing, ends) = (signal(false), Rc::new(Cell::new(0)));
    let told = Rc::clone(&ends);
    let animation = lottie(source(red_sways_over_blue())).playing(is_playing);
    let mut app = alone(animation.on_end(move || told.set(told.get() + 1)));
    app.advance(0.5);
    assert!(is_near(left_of_red(&mut app), 0.0) && !app.needs_frames());
    is_playing.set(true);
    app.advance(0.25);
    let there = left_of_red(&mut app);
    assert!((13.0..=15.5).contains(&there), "{there}");
    is_playing.set(false);
    app.settle();
    assert!(
        is_near(left_of_red(&mut app), there),
        "{}",
        left_of_red(&mut app)
    );
    is_playing.set(true);
    app.settle();
    assert_eq!(ends.get(), 1);
    is_playing.set(false);
    app.settle();
    is_playing.set(true);
    app.advance(0.25);
    let again = left_of_red(&mut app);
    assert!((13.0..=15.5).contains(&again), "{again} from the start");
    app.settle();
    assert_eq!(ends.get(), 2);
}

#[test]
fn it_follows_a_signal_instead_of_the_time() {
    let pulled = signal(0.0);
    let mut app = alone(lottie(source(red_sways_over_blue())).progress(pulled));
    for (part, place) in [
        (0.25, 15.0),
        (0.5, 30.0),
        (0.1, 6.0),
        (7.0, 0.0),
        (f32::NAN, 0.0),
    ] {
        pulled.set(part);
        app.settle();
        assert!(
            is_near(left_of_red(&mut app), place),
            "{part}: {}",
            left_of_red(&mut app)
        );
        assert!(!app.needs_frames());
    }
    aratu_ui::animate(pulled, 1.0, 1.0);
    app.advance(0.1);
    assert!(!app.needs_frames(), "the compositor follows a spring too");
}

#[test]
fn a_name_has_another_color_which_may_change() {
    let paint = signal(Rgba::rgb(0, 128, 0));
    let animation = lottie(source(red_sways_over_blue()));
    let mut app = alone(animation.color("Water", paint).progress(0.5));
    assert_eq!(at(&mut app, [10.0, 30.0]), [0, 128, 0]);
    assert_eq!(at(&mut app, [35.0, 15.0]), RED);
    paint.set(Rgba::rgb(9, 9, 9));
    app.settle();
    assert_eq!(at(&mut app, [10.0, 30.0]), [9, 9, 9]);
    let animation = lottie(source(red_grows_for_half_of_the_time()));
    let mut app = alone(animation.color("Sail", paint).progress(0.5));
    assert_eq!(
        at(&mut app, [20.0, 20.0]),
        [9, 9, 9],
        "one that changes too"
    );
}

#[test]
fn names_around_a_shape_tell_it_from_others_of_its_name() {
    const GREEN: Rgba = Rgba::rgb(0, 128, 0);
    let colors = |name: &str| {
        let animation = lottie(source(red_sways_over_blue())).progress(0.5);
        let mut app = alone(animation.color(name, GREEN));
        [[35.0, 15.0], [10.0, 30.0]].map(|place| at(&mut app, place) == [0, 128, 0])
    };
    assert_eq!(colors("Paint"), [true, true], "the boat and the sea");
    assert_eq!(colors("Hull/Paint"), [true, false]);
    assert_eq!(colors("Sea/Water/Paint"), [false, true]);
    assert_eq!(colors("Boat/Hull"), [true, false], "and all that is in it");
    assert_eq!(colors("Boat/Paint"), [false, false], "the hull is between");
}

#[test]
fn less_motion_is_a_picture_of_the_end_or_of_the_fullest_moment() {
    let ends = Rc::new(Cell::new(0));
    let told = Rc::clone(&ends);
    Headless::set_preferences(Preferences {
        reduced_motion: true,
        ..Preferences::NONE
    });
    let mut app = alone(
        lottie(source(red_grows_for_half_of_the_time())).on_end(move || told.set(told.get() + 1)),
    );
    assert_eq!(at(&mut app, [2.0, 2.0]), RED);
    app.advance(0.1);
    assert_eq!((ends.get(), app.needs_frames()), (1, false));
    let mut looping = alone(lottie(source(red_grows_for_half_of_the_time())).looping());
    assert_eq!(at(&mut looping, [2.0, 2.0]), RED);
    let marked = red_grows_for_half_of_the_time().replace(
        r#""cm":"close","tm":40"#,
        r#""cm":"Reduced motion","tm":15"#,
    );
    let mut marked = alone(lottie(source(marked)).looping());
    assert_eq!(at(&mut marked, [2.0, 2.0]), WHITE);
    assert_eq!(at(&mut marked, [20.0, 20.0]), RED);
    Headless::set_preferences(Preferences::NONE);
}

#[test]
fn out_of_sight_it_waits_where_it_is_and_costs_nothing() {
    let position = signal(0.0);
    let animation = Element::from(lottie(source(red_grows_for_half_of_the_time())).looping());
    let mut app = app_with(move || {
        let page = scroll().fill().position(position);
        let below = row().height(2_000.0).shrink(0.0);
        page.child(row().child(animation).shrink(0.0)).child(below)
    });
    app.advance(0.1);
    assert!(app.needs_frames());
    position.set(600.0);
    app.advance(5.0);
    assert!(!app.needs_frames(), "it is out of sight");
    position.set(0.0);
    app.advance(0.05);
    assert!(app.needs_frames());
    assert_eq!(at(&mut app, [20.0, 20.0]), RED);
    assert_eq!(at(&mut app, [2.0, 2.0]), WHITE, "it goes on from there");
}

#[test]
fn it_takes_the_room_that_it_is_given_and_keeps_its_shape() {
    let frame_of = |animation: Lottie| {
        let handle = element_ref();
        let _app = app_with(move || {
            let around = row().reference(handle).child(animation);
            column().fill().align(aratu_ui::Align::Start).child(around)
        });
        let frame = handle.frame().expect("it is there");
        [frame.w, frame.h]
    };
    let wide = r#"{"w":400,"h":100,"fr":60,"ip":0,"op":60,"layers":[]}"#;
    let wide = || lottie(source(wide.into()));
    assert_eq!(frame_of(wide()), [120.0, 30.0]);
    assert_eq!(frame_of(wide().width(80.0)), [80.0, 20.0]);
    assert_eq!(frame_of(wide().height(10.0)), [40.0, 10.0]);
    assert_eq!(frame_of(wide().size(50.0, 50.0)), [50.0, 50.0]);
}

#[test]
fn in_a_box_of_another_shape_it_is_in_the_middle_or_fills_it() {
    let shown = |fit| {
        let animation = lottie(source(red_grows_for_half_of_the_time())).progress(1.0);
        let mut app = alone(animation.size(80.0, 40.0).fit(fit));
        [2.0, 22.0, 78.0].map(|x| at(&mut app, [x, 20.0]))
    };
    assert_eq!(shown(aratu_ui::Fit::Contain), [WHITE, RED, WHITE]);
    assert_eq!(shown(aratu_ui::Fit::Cover), [RED; 3]);
    assert_eq!(shown(aratu_ui::Fit::Fill), [RED; 3]);
}

#[test]
fn a_reader_of_the_screen_hears_its_label_or_nothing() {
    let app = alone(lottie(source(red_sways_over_blue())).label("A boat"));
    assert!(app.find("A boat").is_some());
    let app = alone(lottie(source(red_sways_over_blue())));
    assert_eq!(app.read(), Vec::<String>::new());
}

#[test]
fn one_of_a_server_comes_when_it_is_there_and_a_damaged_one_shows_nothing() {
    respond_with(|request| {
        let is_there = request.url.ends_with("boat.json");
        Ok(Response {
            status: if is_there { 200 } else { 404 },
            body: red_sways_over_blue().into_bytes(),
            ..Response::default()
        })
    });
    let from = |url: &str| lottie(LottieSource::url(url)).progress(0.5);
    let mut app = alone(from("https://example.org/boat.json"));
    assert_eq!(at(&mut app, [10.0, 30.0]), WHITE);
    app.settle();
    assert_eq!(at(&mut app, [10.0, 30.0]), BLUE);
    let mut app = alone(from("https://example.org/none.json"));
    app.settle();
    assert_eq!(at(&mut app, [10.0, 30.0]), WHITE);
    let mut app = alone(lottie(source("{".into())));
    app.settle();
    assert_eq!(at(&mut app, [10.0, 30.0]), WHITE);
}

#[test]
fn one_file_that_many_show_is_read_once_and_leaves_with_the_last() {
    let is_shown: Signal<bool> = signal(true);
    let bytes: Arc<[u8]> = red_sways_over_blue().into_bytes().into();
    let given = Arc::clone(&bytes);
    let mut app = app_with(move || {
        let animation = move || row().child(lottie(Arc::clone(&given)).width(20.0));
        let all = (0..3).map(move |_| show(is_shown, animation.clone()));
        column().fill().children(all)
    });
    app.advance(0.1);
    assert_eq!(
        app.scene().images.len(),
        2,
        "one for each square of the file"
    );
    is_shown.set(false);
    app.settle();
    assert_eq!(app.scene().images.len(), 0);
    let file = LottieFile::read(&*bytes).expect("a movie");
    assert_eq!(file.markers(), ["open", "close"]);
    assert_eq!((file.size(), file.seconds()), ([SIDE; 2], 1.0));
    assert!(file.names().contains(&"Water") && file.not_drawn().is_empty());
}
