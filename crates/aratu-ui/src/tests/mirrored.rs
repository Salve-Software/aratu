//! What runs from right to left. The same app, used by a finger on the other side, hears the same.

use std::f32::consts::FRAC_PI_2;

use aratu_scene::{QuadKind, QuadStyle, Rect};

use super::{BLUE, GREEN, RED};
use crate::canvas::{Path, canvas};
use crate::host::scrolling::scroll_at;
use crate::host::{environment, testing};
use crate::{
    Align, Config, Corners, Element, Fit, Gradient, Headless, Image, Insets, PanAxis, Rgba, Signal,
    Spring, Stack, Transition, column, element_ref, horizontal_scroll, image, is_right_to_left,
    list, row, run, safe_area, show, signal, stack, text, text_input, write_words,
};

const WIDTH: f32 = 300.0;

// While it is open, as the first words of an app may do.
fn turn(app: &mut Headless, is_mirrored: bool) {
    environment::set_right_to_left(is_mirrored);
    app.settle();
}

type Told = Signal<Vec<String>>;

fn tell(told: Told, what: &str, numbers: impl IntoIterator<Item = f32>) {
    let numbers = numbers
        .into_iter()
        .map(|number| (number * 10.0).round() as i64);
    let numbers: Vec<_> = numbers.collect();
    told.update(|told| told.push(format!("{what} {numbers:?}")));
}

struct Person {
    app: Headless,
    is_mirrored: bool,
}

impl Person {
    fn point(&self, [x, y]: [f32; 2]) -> [f32; 2] {
        [if self.is_mirrored { WIDTH - x } else { x }, y]
    }

    fn drag(&mut self, from: [f32; 2], to: [f32; 2], seconds: f32) {
        let [from, to] = [from, to].map(|at| self.point(at));
        self.app.drag(from, to, seconds);
    }

    fn tap(&mut self, at: [f32; 2]) {
        let [x, y] = self.point(at);
        self.app.tap_at(x, y);
    }

    fn turn_wheel(&mut self, at: [f32; 2], [across, down]: [f32; 2]) {
        let [x, y] = self.point(at);
        let across = if self.is_mirrored { -across } else { across };
        assert!(scroll_at(self.app.scene(), x, y, across, down));
        self.app.settle();
    }

    // As it would be in what is not mirrored.
    fn frame(&self, label: &str) -> Rect {
        let [x, y, w, h] = self.app.find(label).expect(label).frame;
        let x = if self.is_mirrored { WIDTH - x - w } else { x };
        Rect::new(x, y, w, h)
    }
}

fn on_both_sides(root: fn(Told) -> Element, acts: impl Fn(&mut Person, Told)) -> Vec<String> {
    let [one, other] = [false, true].map(|is_mirrored| {
        let told = signal(Vec::new());
        let mut app = Headless::new(WIDTH, 400.0, 2.0, move || root(told));
        turn(&mut app, is_mirrored);
        let mut person = Person { app, is_mirrored };
        acts(&mut person, told);
        told.get()
    });
    let mut pairs = one.iter().zip(&other);
    if let Some((one, other)) = pairs.find(|(one, other)| one != other) {
        panic!("{one} from the left, {other} from the right");
    }
    assert_eq!(one.len(), other.len());
    one
}

fn named(name: &'static str) -> Element {
    row().size(40.0, 20.0).accessibility_label(name)
}

#[test]
fn rows_begin_at_the_right_and_left_is_where_they_begin() {
    let mut app = Headless::new(WIDTH, 400.0, 2.0, || {
        let line = row().padding_left(10.0).gap(5.0);
        let pinned = named("pinned").absolute().left(30.0).top(50.0);
        let ends = column().align(Align::End).child(named("end"));
        column()
            .child(line.child(named("first")).child(named("second")))
            .child(ends)
            .child(pinned)
    });
    turn(&mut app, true);
    let left = |name: &str| app.find(name).expect(name).frame[0];
    assert_eq!(left("first"), WIDTH - 10.0 - 40.0);
    assert_eq!(left("second"), WIDTH - 10.0 - 40.0 - 5.0 - 40.0);
    assert_eq!(left("pinned"), WIDTH - 30.0 - 40.0);
    assert_eq!(left("end"), 0.0);
}

#[test]
fn what_a_finger_does_on_the_other_side_is_told_the_same() {
    let root = |told: Told| {
        let inner = row()
            .size(120.0, 60.0)
            .accessibility_label("inner")
            .on_tap_at(move |tap| tell(told, "tap", tap.about.into_iter().chain(tap.size)))
            .on_pan(PanAxis::Right, move |pan| {
                let numbers = [pan.from, pan.at, pan.by, pan.step, pan.speed];
                tell(told, "pan", numbers.into_iter().flatten());
            });
        let ink = row().size(200.0, 100.0).background(RED);
        let ink = ink.on_touch(move |touch| {
            tell(told, "touch", touch.at.into_iter().chain(touch.in_window));
        });
        column()
            .padding_edges(Insets {
                left: 20.0,
                ..Insets::default()
            })
            .child(inner)
            .child(ink)
    };
    let told = on_both_sides(root, |person, _| {
        person.tap([30.0, 10.0]);
        person.drag([40.0, 30.0], [110.0, 35.0], 0.2);
        person.drag([110.0, 30.0], [40.0, 30.0], 0.2);
        person.drag([50.0, 70.0], [90.0, 120.0], 0.1);
    });
    assert_eq!(told[0], "tap [-500, -200, 1200, 600]");
    let count = |what: &str| told.iter().filter(|told| told.starts_with(what)).count();
    for what in ["pan", "touch"] {
        assert!(count(what) > 5, "{what} {}", count(what));
    }
}

#[test]
fn two_fingers_on_the_other_side_do_the_same() {
    let [one, other] = [false, true].map(|is_mirrored| {
        let last = signal([[0.0; 2]; 4]);
        let mut app = Headless::new(WIDTH, 400.0, 2.0, move || {
            let photo = row().size(200.0, 100.0).background(BLUE);
            let photo = photo.on_pinch(move |pinch| {
                last.set([pinch.about, pinch.by, pinch.size, [pinch.scale, pinch.turn]]);
            });
            column().align(Align::Start).child(photo)
        });
        turn(&mut app, is_mirrored);
        let mut person = Person { app, is_mirrored };
        let radians = if is_mirrored { -0.6 } else { 0.6 };
        let about = person.point([70.0, 40.0]);
        person.app.pinch(about, [40.0, 90.0], radians, 0.2);
        last.get()
    });
    assert!(one[3][0] > 1.5 && one[3][1] > 0.4, "{one:?}");
    let sides = one
        .into_iter()
        .zip(other)
        .flat_map(|(one, other)| [0, 1].map(|at| one[at] - other[at]));
    assert!(
        sides.into_iter().all(|by| by.abs() < 1.0),
        "{one:?} and {other:?}"
    );
}

fn shelf(told: Told) -> Element {
    let position = signal(0.0);
    let cards = (0..12).map(|at| {
        row()
            .size(80.0, 60.0)
            .shrink(0.0)
            .accessibility_label(format!("Card {at}"))
    });
    let shelf = horizontal_scroll().height(60.0).position(position);
    let shown = move || {
        tell(told, "at", [position.get() as f32]);
        "shelf"
    };
    column().child(shelf.children(cards)).child(text(shown))
}

#[test]
fn what_scrolls_across_begins_at_the_right_and_goes_on_to_the_left() {
    let told = on_both_sides(shelf, |person, _| {
        assert_eq!(person.frame("Card 0").x, 0.0);
        person.drag([250.0, 30.0], [100.0, 30.0], 0.4);
        person.app.settle();
        person.drag([200.0, 30.0], [120.0, 30.0], 0.05);
        person.app.settle();
        person.turn_wheel([100.0, 30.0], [-120.0, 0.0]);
        person.drag([100.0, 30.0], [290.0, 30.0], 0.05);
        person.app.settle();
    });
    assert!(told.len() > 10, "{told:?}");
}

#[test]
fn a_test_scrolls_to_what_is_out_of_sight_at_the_left() {
    on_both_sides(shelf, |person, _| {
        person.app.scroll_to("Card 11");
        assert_eq!(person.frame("Card 11").x + 80.0, WIDTH);
        person.app.scroll_to("Card 0");
        assert_eq!(person.frame("Card 0").x, 0.0);
    });
    on_both_sides(
        |_| {
            let card = |at: Signal<usize>| text(move || format!("Row {}", at.get()));
            list(|| 200, 50.0, card).horizontal().height(60.0)
        },
        |person, _| {
            person.app.scroll_to("Row 60");
            let here = person.frame("Row 60");
            assert!(here.x >= 0.0 && here.x + 50.0 <= WIDTH, "{here:?}");
        },
    );
}

#[test]
fn an_element_may_run_its_own_way_with_all_that_is_in_it() {
    let root = || {
        let pair = || row().gap(4.0).child(named("one")).child(named("two"));
        let player = row().left_to_right().width(100.0).padding_left(8.0);
        row().child(named("before")).child(player.child(pair()))
    };
    let mut app = Headless::new(WIDTH, 400.0, 2.0, root);
    let left = |app: &Headless, name: &str| app.find(name).expect(name).frame[0];
    let names = ["before", "one", "two"];
    assert_eq!(names.map(|name| left(&app, name)), [0.0, 48.0, 92.0]);
    turn(&mut app, true);
    let expected = [260.0, 168.0, 212.0];
    assert_eq!(names.map(|name| left(&app, name)), expected);

    let mirrored = || column().child(root().right_to_left()).child(named("after"));
    let app = Headless::new(WIDTH, 400.0, 2.0, mirrored);
    assert_eq!(names.map(|name| left(&app, name)), expected);
    assert_eq!(left(&app, "after"), 0.0, "only that element");
}

#[test]
fn what_leaves_an_element_goes_the_way_that_it_ran() {
    let is_shown = signal(true);
    let mut app = Headless::new(WIDTH, 400.0, 2.0, move || {
        let away = Transition::fade().offset([30.0, 0.0]);
        let gone = move || named("gone").background(RED).transition(away);
        let holder = row().width(200.0).padding_left(10.0).right_to_left();
        holder.child(show(is_shown, gone)).child(named("stays"))
    });
    let red = |app: &Headless| -> Vec<f32> {
        let layers = app.scene().order().iter().map(|layer| &app.scene()[*layer]);
        let moved = layers.filter(|layer| layer.placement().opacity < 1.0);
        moved.map(|layer| layer.placement().offset[0]).collect()
    };
    assert_eq!(app.find("gone").expect("it").frame[0], 150.0);
    is_shown.set(false);
    app.advance(0.05);
    let offsets = red(&app);
    assert!(
        offsets.iter().any(|offset| (110.0..150.0).contains(offset)),
        "{offsets:?}"
    );
}

#[test]
fn a_place_that_an_element_tells_is_where_another_one_goes() {
    for is_mirrored in [false, true] {
        let anchor = element_ref();
        let place = signal(Rect::default());
        let mut app = Headless::new(WIDTH, 400.0, 2.0, move || {
            let menu = row().absolute().left(move || place.get().x);
            let menu = menu.top(move || place.get().y).size(40.0, 20.0);
            let bar = row()
                .padding_left(33.0)
                .child(named("button").reference(anchor));
            column()
                .fill()
                .child(bar)
                .child(menu.accessibility_label("menu"))
        });
        turn(&mut app, is_mirrored);
        place.set(anchor.frame().expect("it is mounted"));
        app.settle();
        let frames = ["button", "menu"].map(|name| app.find(name).expect(name).frame);
        assert_eq!(frames[0], frames[1]);
        assert_eq!(place.get().x, 33.0);
    }
}

#[test]
fn a_notch_on_one_side_covers_the_start_or_the_end_of_lines() {
    let mut app = Headless::new(WIDTH, 400.0, 2.0, || {
        let whole = column().fill().padding_edges(safe_area);
        whole.child(row().fill().accessibility_label("clear"))
    });
    for is_mirrored in [false, true] {
        turn(&mut app, is_mirrored);
        app.set_safe_area(Insets {
            left: 44.0,
            ..Insets::default()
        });
        let [x, _, width, _] = app.find("clear").expect("it").frame;
        assert_eq!([x, width], [44.0, WIDTH - 44.0], "{is_mirrored}");
        assert_eq!(safe_area().right > 0.0, is_mirrored);
        app.set_safe_area(Insets::default());
    }
}

fn styles(app: &Headless, fill: Rgba) -> Vec<(Rect, QuadStyle)> {
    let layers = app.scene().order().iter().map(|layer| &app.scene()[*layer]);
    let quads = layers.flat_map(|layer| {
        let rects = layer.quads.rects().iter().copied();
        rects.zip(layer.quads.styles().iter().copied())
    });
    quads.filter(|(_, style)| style.fill == fill).collect()
}

#[test]
fn corners_edges_and_gradients_are_on_the_other_side() {
    let mut app = Headless::new(WIDTH, 400.0, 2.0, || {
        let bubble = row().size(80.0, 40.0).background(RED).radius(10.0);
        let bubble = bubble.corner_radius(Corners::BOTTOM_LEFT, 2.0);
        let quote = row()
            .size(80.0, 40.0)
            .border_edges(Insets::left(3.0), GREEN);
        let fading = Gradient::new([BLUE, Rgba::TRANSPARENT]).angle(FRAC_PI_2);
        let fading = row().size(80.0, 40.0).gradient(fading);
        column()
            .align(Align::Start)
            .children([bubble, quote, fading])
    });
    let looks = |app: &Headless| {
        let [bubble, line, fading] = [RED, GREEN, BLUE].map(|color| styles(app, color)[0]);
        let QuadKind::Gradient { radians } = fading.1.kind() else {
            panic!("{:?}", fading.1);
        };
        (bubble.1.radii().to_array(), [line.0.x, line.0.w], radians)
    };
    let (corners, line, radians) = looks(&app);
    assert_eq!((corners, line), ([10.0, 10.0, 2.0, 10.0], [0.0, 3.0]));
    turn(&mut app, true);
    let (corners, line, mirrored) = looks(&app);
    assert_eq!(
        (corners, line),
        ([10.0, 10.0, 10.0, 2.0], [WIDTH - 3.0, 3.0])
    );
    assert!((radians + mirrored - 4.0 * FRAC_PI_2).abs() < 0.01);
    turn(&mut app, false);
    assert_eq!(looks(&app), ([10.0, 10.0, 2.0, 10.0], [0.0, 3.0], radians));
}

#[test]
fn a_drawing_stays_as_it_is_drawn() {
    let touched = signal([0.0; 2]);
    let mut app = Headless::new(WIDTH, 400.0, 1.0, move || {
        let bar = canvas(|canvas| canvas.fill(&Path::rect(Rect::new(0.0, 0.0, 20.0, 50.0)), RED));
        let bar = bar
            .size(100.0, 50.0)
            .on_touch(move |touch| touched.set(touch.at));
        column().align(Align::Start).child(bar)
    });
    turn(&mut app, true);
    app.settle();
    let picture = app.picture();
    let red = |x: usize| picture.pixels()[(25 * 300 + x) * 4..][..3] == [255, 0, 0];
    assert_eq!([201, 218, 222, 298].map(red), [true, true, false, false]);
    app.press([210.0, 20.0]);
    assert_eq!(touched.get(), [10.0, 20.0]);
    app.lift();
}

#[test]
fn a_photo_keeps_its_sides_and_is_an_element_as_any_other() {
    let touched = signal(Vec::new());
    let mut app = Headless::new(WIDTH, 400.0, 1.0, move || {
        let photo = || {
            let texels = [[255, 0, 0, 255], [0, 0, 255, 255]].concat();
            image(Image::new(2, 1, texels).expect("a size"))
                .fit(Fit::Fill)
                .size(100.0, 50.0)
                .radius(20.0)
                .corners(Corners::LEFT)
                .on_touch(move |touch| touched.update(|all| all.push(touch.at[0])))
        };
        let photos = column().align(Align::Start).child(photo());
        photos.child(photo().left_to_right())
    });
    turn(&mut app, true);
    let picture = app.picture();
    let color = |x: usize, y: usize| picture.pixels()[(y * 300 + x) * 4..][..3].to_vec();
    for y in [25, 75] {
        assert_eq!([color(205, y), color(295, y)], [[255, 0, 0], [0, 0, 255]]);
    }
    let corners = [(201, 1), (298, 1), (201, 51), (298, 51)];
    let is_round = corners.map(|(x, y)| color(x, y) == color(10, 10));
    assert_eq!(is_round, [false, true, true, false]);
    for y in [25.0, 75.0] {
        app.press([210.0, y]);
        app.lift();
    }
    let began: Vec<f32> = touched.get().into_iter().step_by(2).collect();
    assert_eq!(began, [90.0, 10.0]);
}

#[test]
fn the_screen_before_is_found_under_the_other_edge() {
    let root = |told: Told| {
        let screens = Stack::with_screens(1, [2]).swipe_back(true);
        let depth = move || {
            tell(told, "depth", [screens.depth() as f32]);
            "depth"
        };
        let page = |number| {
            column()
                .fill()
                .background(BLUE)
                .child(text(format!("Page {number}")))
        };
        column()
            .fill()
            .child(stack(screens, page).flex(1.0))
            .child(text(depth))
    };
    let told = on_both_sides(root, |person, _| {
        person.drag([280.0, 100.0], [40.0, 100.0], 0.2);
        person.app.settle();
        assert!(person.app.find("Page 2").is_some(), "that is the way on");
        person.app.press(person.point([20.0, 100.0]));
        person.app.move_finger(person.point([160.0, 100.0]), 0.2);
        assert!((person.frame("Page 2").x - 130.0).abs() < 12.0);
        person.app.move_finger(person.point([270.0, 100.0]), 0.1);
        person.app.lift();
        person.app.settle();
        assert!(person.app.find("Page 1").is_some());
    });
    assert_eq!(told, ["depth [20]", "depth [10]"]);
}

#[test]
fn what_grows_or_moves_by_itself_goes_from_where_it_was() {
    let root = |told: Told| {
        let width = signal(60.0);
        let grown = row().width(width).height(30.0).background(RED);
        let grown = grown.animate_layout(Spring::default());
        let next = named("next")
            .background(BLUE)
            .animate_layout(Spring::default());
        let next = next.on_tap(move || {
            tell(told, "grows", []);
            width.set(180.0);
        });
        column().child(row().child(grown).child(next))
    };
    on_both_sides(root, |person, told| {
        person.tap([80.0, 10.0]);
        let layers = |person: &Person| {
            let scene = person.app.scene();
            let mut seen: Vec<i64> = Vec::new();
            for layer in scene.order() {
                let (layer, place) = (&scene[*layer], scene[*layer].placement());
                for rect in layer.quads.rects().iter().filter(|rect| rect.w > 0.0) {
                    let (x, w) = (rect.x + place.offset[0], rect.w + place.stretch[0]);
                    let x = if person.is_mirrored { WIDTH - x - w } else { x };
                    seen.extend([x, w].map(|side| side.round() as i64));
                }
            }
            seen
        };
        for _ in 0..12 {
            person.app.advance(0.03);
            let seen = layers(person);
            told.update(|told| told.push(format!("{seen:?}")));
        }
    });
}

#[test]
fn a_field_is_written_in_from_the_right() {
    let words = signal(String::new());
    let mut app = Headless::new(WIDTH, 400.0, 2.0, move || {
        let field = text_input(words).width(200.0).accessibility_label("note");
        column().align(Align::Start).child(field)
    });
    turn(&mut app, true);
    app.tap("note");
    let caret = |app: &mut Headless| {
        app.settle();
        testing::caret_at(words.get().len())
    };
    let empty = caret(&mut app);
    assert!(empty.x > WIDTH - 12.0, "{empty:?}");
    app.type_text("a");
    assert!(
        caret(&mut app).x > WIDTH - 12.0,
        "an English word ends at the right"
    );
    app.type_text(" long line that is wider than the whole of the field by far");
    let end = caret(&mut app);
    assert!((100.0..=WIDTH).contains(&end.x), "{end:?}");
}

write_words! { (crate) ("en", "ar")
    hello { en: "Hello", ar: "مرحبا" }
}

#[test]
fn an_app_runs_as_the_language_that_its_user_reads() {
    let open = |languages: &'static [&'static str]| {
        let config = Config {
            languages,
            ..Config::default()
        };
        Headless::launch(move || {
            run(config, || {
                let way = if is_right_to_left() {
                    "to the left"
                } else {
                    "to the right"
                };
                column()
                    .align(Align::Start)
                    .child(text(way))
                    .child(named("mark"))
            })
        })
    };
    let way = |app: &Headless| {
        let is_mirrored = app.find("to the left").is_some();
        let left = app.find("mark").expect("it").frame[0];
        assert_eq!(left > 0.0, is_mirrored);
        is_mirrored
    };
    Headless::set_locale("ar-EG");
    assert!(way(&open(&["en", "ar"])));
    assert!(!way(&open(&["en", "pt"])), "it has no Arabic");
    assert!(!way(&open(&[])), "it says nothing of its languages");
    Headless::set_locale("en");
    assert!(!way(&open(&["en", "ar"])));
    assert!(way(&open(&["he"])), "it has nothing else");
}

#[test]
fn the_first_words_turn_an_app_that_did_not_tell_its_languages() {
    Headless::set_locale("ar");
    let app = Headless::new(WIDTH, 400.0, 2.0, || {
        column()
            .align(Align::Start)
            .child(named("mark"))
            .child(text(hello()))
    });
    assert_eq!(app.find("mark").expect("it").frame[0], WIDTH - 40.0);
}
