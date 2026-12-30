use std::cell::{Cell, RefCell};
use std::f32::consts::FRAC_PI_2;
use std::rc::Rc;

use aratu_scene::{Image, Scene};

use super::{BLUE, NOTHING, RED};
use crate::canvas::{Canvas, Path, TextStyle, canvas};
use crate::host::{environment, flush};
use crate::{
    Config, Element, FontFamily, Gradient, Headless, Node, Rect, Rgba, Role, TextAlign, Weight,
    background, column, images, light_dark, mount, row, run, scroll, signal, spawn, text,
};

const SIZE: [f32; 2] = [200.0, 80.0];
const INK: Rgba = Rgba::rgb(20, 40, 60);

pub(super) fn show(scale: f32, element: impl FnOnce() -> Element) -> Headless {
    let mut app = Headless::new(SIZE[0], SIZE[1], scale, element);
    app.set_background(Rgba::WHITE);
    app
}

pub(super) fn drawn(scale: f32, draw: impl Fn(&mut Canvas) + 'static) -> Image {
    show(scale, || canvas(draw).fill()).picture()
}

fn of_element(scale: f32, element: Element, [x, y]: [f32; 2]) -> Image {
    let around = column().fill().align(crate::Align::Start);
    show(scale, || around.padding_edges(corner(x, y)).child(element)).picture()
}

fn corner(left: f32, top: f32) -> crate::Insets {
    crate::Insets {
        left,
        top,
        ..crate::Insets::all(0.0)
    }
}

pub(super) fn most_apart(one: &Image, other: &Image) -> u8 {
    assert_eq!((one.width(), one.height()), (other.width(), other.height()));
    let (one, other) = (one.pixels(), other.pixels());
    let apart = one.iter().zip(other.iter());
    apart
        .map(|(one, other)| one.abs_diff(*other))
        .max()
        .unwrap_or(0)
}

// The box of points around all that is not white.
fn ink_of(image: &Image, scale: f32) -> Rect {
    let width = image.width() as usize;
    let pixels = image.pixels();
    let inked = pixels.chunks_exact(4).enumerate();
    let inked = inked.filter(|(_, texel)| texel[..3].iter().any(|channel| *channel < 128));
    let at = inked.map(|(at, _)| [at % width, at / width]);
    let around = at.fold([[usize::MAX; 2], [0; 2]], |[low, high], [x, y]| {
        [
            [low[0].min(x), low[1].min(y)],
            [high[0].max(x + 1), high[1].max(y + 1)],
        ]
    });
    let [[left, top], [right, bottom]] = around.map(|end| end.map(|side| side as f32 / scale));
    Rect::new(left, top, right - left, bottom - top)
}

#[test]
fn a_text_has_the_pixels_of_one_in_an_element() {
    let texts = [
        "Low tide at 14:20",
        "AVA fi 0.75 m, 12°",
        "Żółw Ünïcödé",
        "Прилив в 14:20",
        "المد الساعة 14:20",
        "גאות 14:20 at sea",
        "高潮は午後",
        "ज्वार भाटा",
        "Sun ☀️ and 🌊👩🏽‍🚀",
        "Two\nlines",
    ];
    let at = [7.3, 5.6];
    for scale in [1.0, 2.0, 2.625, 3.0] {
        for words in texts {
            let style = TextStyle::new(17.0).text_align_vertical(TextAlign::Start);
            let own = drawn(scale, move |canvas| canvas.text(words, at, style, INK));
            let element = of_element(scale, text(words).font_size(17.0).color(INK), at);
            let most = most_apart(&own, &element);
            assert!(most <= 2, "{words} at {scale}: {most} levels");
        }
    }
}

#[test]
fn a_text_in_another_style_has_the_pixels_of_one_in_an_element() {
    const WORDS: &str = "Ebb 1023 and a flood past";
    let top = |size| TextStyle::new(size).text_align_vertical(TextAlign::Start);
    let element = |size| text(WORDS).font_size(size).color(INK);
    let pairs: [(TextStyle, Element); 8] = [
        (top(12.0).bold(), element(12.0).bold()),
        (
            top(12.0).weight(Weight::THIN),
            element(12.0).weight(Weight::THIN),
        ),
        (top(13.0).italic(), element(13.0).italic()),
        (
            top(11.0).letter_spacing(1.5),
            element(11.0).letter_spacing(1.5),
        ),
        (top(14.0).tabular_figures(), element(14.0).tabular_figures()),
        (
            top(12.0).max_width(90.0).line_height(22.0),
            element(12.0).max_width(90.0).line_height(22.0),
        ),
        (
            top(12.0).max_width(90.0).max_lines(2),
            element(12.0).max_width(90.0).max_lines(2),
        ),
        (
            top(12.0).max_width(90.0).max_lines(1).without_ellipsis(),
            element(12.0)
                .max_width(90.0)
                .max_lines(1)
                .without_ellipsis(),
        ),
    ];
    for (number, (style, element)) in pairs.into_iter().enumerate() {
        let own = drawn(2.0, move |canvas| {
            canvas.text(WORDS, [4.0, 3.0], style, INK);
        });
        let wide = element.shrink(0.0);
        let most = most_apart(&own, &of_element(2.0, wide, [4.0, 3.0]));
        assert!(most <= 2, "style {number}: {most} levels");
    }
}

#[test]
fn a_text_lies_to_its_point_as_its_style_says() {
    use TextAlign::{Center, End, Start};
    let point = [100.0, 40.0];
    let ink = |style: TextStyle| {
        let draw = move |canvas: &mut Canvas| canvas.text("HHH", point, style, Rgba::BLACK);
        ink_of(&drawn(2.0, draw), 2.0)
    };
    let style = TextStyle::new(20.0);
    let on_baseline = ink(style);
    assert_eq!(on_baseline.y + on_baseline.h, point[1]);
    assert!((point[0]..point[0] + 3.0).contains(&on_baseline.x));
    let lefts = [Start, Center, End].map(|align| ink(style.text_align(align)).x - point[0]);
    let [start, center, end] = lefts;
    assert!((center + on_baseline.w / 2.0).abs() < 1.0, "{lefts:?}");
    assert!((start - (-end - on_baseline.w)).abs() < 1.0, "{lefts:?}");
    let tops = [Start, Center, End].map(|align| ink(style.text_align_vertical(align)).y);
    assert!(
        tops[0] > point[1] && tops[2] + on_baseline.h < point[1],
        "{tops:?}"
    );
    let middle = tops[1] + on_baseline.h / 2.0;
    assert!((middle - point[1]).abs() <= 1.0, "{tops:?}");
}

#[test]
fn a_text_from_right_to_left_is_on_the_same_side_of_its_point() {
    use TextAlign::{Center, End, Start};
    let ink = |align: TextAlign| {
        let style = TextStyle::new(16.0).text_align(align);
        let words = "المد الساعة";
        ink_of(
            &drawn(2.0, move |canvas| {
                canvas.text(words, [100.0, 40.0], style, Rgba::BLACK);
            }),
            2.0,
        )
    };
    let [start, center, end] = [Start, Center, End].map(ink);
    assert!(start.x >= 99.0 && start.w > 40.0, "{start:?}");
    assert!(end.x + end.w <= 101.0, "{end:?}");
    let middle = center.x + center.w / 2.0;
    assert!((middle - 100.0).abs() <= 1.5, "{center:?}");
}

#[test]
fn a_text_is_as_large_as_it_was_measured() {
    let sizes = Rc::new(RefCell::new(Vec::new()));
    let seen = Rc::clone(&sizes);
    let style = TextStyle::new(15.0);
    let element = canvas(move |canvas| {
        let mut sizes = seen.borrow_mut();
        sizes.push(canvas.measure_text("Low tide", style));
        sizes.push(canvas.measure_text("Low tide", style.max_width(40.0)));
        sizes.push(canvas.measure_text(1023, 15.0));
        sizes.push(canvas.measure_text("", 15.0));
    });
    let label = |words: &'static str| text(words).font_size(15.0);
    let texts = column().align(crate::Align::Start).child(label("Low tide"));
    let app = show(2.0, || {
        texts.child(label("1023")).child(element.size(9.0, 9.0))
    });
    let frame = |words: &str| app.find(words).expect("a text").frame;
    let ([.., wide, line], [.., number, _]) = (frame("Low tide"), frame("1023"));
    let sizes = sizes.borrow();
    let [one, two, digits, nothing] = sizes[..] else {
        panic!("it is drawn once: {sizes:?}");
    };
    let is_near = |measured: f32, shown: f32| measured <= shown && measured + 0.5 > shown;
    assert!(
        is_near(one[0], wide) && is_near(digits[0], number),
        "{sizes:?}"
    );
    assert!(is_near(one[1], line), "{} is {line}", one[1]);
    assert!(two[0] <= 40.0 && two[1] > 1.9 * one[1], "{two:?}");
    assert_eq!(nothing, [0.0, one[1]]);
}

#[test]
fn letters_are_as_large_as_the_user_has_them() {
    let measured = signal([0.0; 2]);
    let mut app = show(2.0, move || {
        let drawn = canvas(move |canvas| {
            let style = TextStyle::new(16.0).text_align_vertical(TextAlign::Start);
            canvas.text("Harbor", [0.0, 0.0], style, INK);
            measured.set(canvas.measure_text("Harbor", style));
        });
        drawn.fill()
    });
    let before = measured.get();
    app.set_text_scale(2.0);
    app.settle();
    let after = measured.get();
    assert!((after[1] - 2.0 * before[1]).abs() < 0.01, "{after:?}");
    let own = app.picture();
    let mut element = show(2.0, || {
        let label = text("Harbor").font_size(16.0).color(INK);
        column().fill().align(crate::Align::Start).child(label)
    });
    element.set_text_scale(2.0);
    assert!(most_apart(&own, &element.picture()) <= 2);
}

#[test]
fn a_text_takes_a_gradient_and_is_cut_and_faded_as_a_path_is() {
    let style = TextStyle::new(60.0).bold();
    let write = move |canvas: &mut Canvas| canvas.text("HH", [10.0, 60.0], style, RED);
    let faded = drawn(1.0, move |canvas| canvas.fade(0.5, write));
    let whole = drawn(1.0, write);
    let cut = drawn(1.0, move |canvas| {
        canvas.clip(&Path::rect(Rect::new(0.0, 0.0, 30.0, 80.0)), write);
    });
    let colors = Gradient::new([RED, BLUE]).angle(FRAC_PI_2);
    let shaded = drawn(1.0, move |canvas| {
        canvas.text("HH", [10.0, 60.0], style, colors.clone());
    });
    let at = |image: &Image, x: usize| {
        let texel = (40 * image.width() as usize + x) * 4;
        let pixels = image.pixels();
        [0, 1, 2].map(|channel| pixels[texel + channel])
    };
    let row = (0..image_width(&whole)).filter(|x| at(&whole, *x) == [255, 0, 0]);
    let row: Vec<usize> = row.collect();
    let (first, last) = (row[0], row[row.len() - 1]);
    assert!(first < 30 && last > 60, "{row:?}");
    assert!(at(&faded, first)[1].abs_diff(128) <= 1);
    assert_eq!((at(&cut, first), at(&cut, last)), ([255, 0, 0], [255; 3]));
    let [red, _, blue] = at(&shaded, first);
    assert!(red > 200 && blue < 60, "{red}, {blue}");
    let [red, _, blue] = at(&shaded, last);
    assert!(red < 60 && blue > 200, "{red}, {blue}");
}

fn image_width(image: &Image) -> usize {
    image.width() as usize
}

#[test]
fn only_a_number_that_changed_is_painted_again() {
    let level = signal(10);
    let chart = canvas(move |canvas| {
        for hour in 0..5 {
            canvas.text(format!("{hour}h"), [hour as f32 * 30.0, 70.0], 12.0, INK);
        }
        canvas.text(level.get(), [60.0, 20.0], 12.0, INK);
        canvas.text("m", [90.0, 20.0], 12.0, INK);
    });
    let mut scene = Scene::new();
    let draw = |scene: &mut Scene| flush::flush(scene, SIZE[0], SIZE[1], 1.0);
    mount(
        &mut scene,
        chart.size(SIZE[0], SIZE[1]),
        SIZE[0],
        SIZE[1],
        1.0,
    );
    for number in [11, 12, 13] {
        level.set(number);
        draw(&mut scene);
    }
    scene.images.take_updates();
    for number in [14, 27, 9] {
        level.set(number);
        draw(&mut scene);
        let updates = scene.images.take_updates();
        let [(_, region)] = updates[..] else {
            panic!("{updates:?} for {number}");
        };
        assert!(region.width <= 16 && region.height <= 11, "{region:?}");
    }
}

#[test]
fn texts_that_come_go_and_change_end_as_if_they_were_drawn_anew() {
    let step = signal(0_usize);
    let draw = |canvas: &mut Canvas, step: usize| {
        let style = TextStyle::new(12.0).text_align(TextAlign::Center);
        for place in 0..6 {
            if (step + place).is_multiple_of(4) {
                continue;
            }
            let words = format!("{}h", (place + step / 3) * 6);
            canvas.measure_text(&words, style);
            canvas.text(&words, [20.0 + 30.0 * place as f32, 60.0], style, INK);
        }
        let color = if step.is_multiple_of(2) { RED } else { BLUE };
        canvas.text("Tide", [3.0 * step as f32, 20.0], 15.0, color);
        canvas.text("Tide", [3.0 * step as f32 + 1.0, 21.0], 15.0, INK);
    };
    let mut app = show(2.0, move || {
        canvas(move |canvas| draw(canvas, step.get())).fill()
    });
    let mut pictures = Vec::new();
    for at in 0..14 {
        step.set(at * 5 % 11);
        app.advance(0.01);
        pictures.push((at * 5 % 11, app.picture()));
    }
    for (step, picture) in pictures {
        let anew = drawn(2.0, move |canvas| draw(canvas, step));
        assert!(most_apart(&picture, &anew) <= 1, "step {step}");
    }
}

#[test]
fn letters_are_fine_in_an_element_that_is_shown_larger() {
    let grown = signal(1.0_f32);
    let write = |canvas: &mut Canvas| {
        let style = TextStyle::new(12.0).text_align_vertical(TextAlign::Start);
        canvas.text("Harbor", [0.0, 0.0], style, INK);
    };
    let bytes = |app: &Headless| app.scene().images.bytes();
    let mut app = show(1.0, move || {
        let drawn = canvas(write).size(50.0, 20.0);
        column().child(drawn).scale(move || grown.get())
    });
    let small = bytes(&app);
    grown.set(2.0);
    app.settle();
    app.advance(1.0);
    let large = bytes(&app);
    assert!(large > 3 * small, "{small} to {large} bytes");
    let of_images = |app: &Headless| {
        let (_, image) = app.scene().images.slot(0).expect("the canvas");
        (image.width(), image.height(), image.pixels().into_owned())
    };
    let fine = images::draw([50.0, 20.0], 2.0, write);
    let (width, height, pixels) = of_images(&app);
    let rows = fine.rows(aratu_scene::TexelRegion {
        x: 0,
        y: 0,
        width: fine.width(),
        height: fine.height(),
    });
    let ink = |texels: &[u8]| {
        texels
            .iter()
            .skip(3)
            .step_by(4)
            .map(|a| u64::from(*a))
            .sum::<u64>()
    };
    let whole: u64 = rows.expect("own pixels").map(ink).sum();
    assert_eq!(ink(&pixels), whole, "{width} by {height}");
    grown.set(1.0);
    app.settle();
    app.advance(1.0);
    assert!(bytes(&app) < large / 3, "{} bytes", bytes(&app));
}

#[test]
fn letters_with_a_bound_grow_no_further() {
    let measured = signal([0.0; 2]);
    let mut app = show(1.0, move || {
        let drawn = canvas(move |canvas| {
            let style = TextStyle::new(20.0).line_height(20.0);
            let free = canvas.measure_text("Harbor", style);
            let bounded = canvas.measure_text("Harbor", style.max_text_scale(1.5));
            measured.set([free[1], bounded[1]]);
        });
        drawn.fill()
    });
    let mut heights_at = |scale: f32| {
        app.set_text_scale(scale);
        app.settle();
        measured.get()
    };
    assert_eq!(heights_at(1.2), [24.0, 24.0]);
    assert_eq!(heights_at(2.0), [40.0, 30.0]);
}

#[test]
fn an_image_has_texts_as_large_and_heavy_as_written_on_any_thread() {
    let draw = || {
        images::draw([120.0, 30.0], 2.0, |canvas| {
            let [width, _] = canvas.measure_text("Harbor", 16.0);
            canvas.text("Harbor", [2.0, 20.0], 16.0, INK);
            canvas.fill(&Path::rect(Rect::new(0.0, 25.0, width, 2.0)), INK);
        })
    };
    let here = draw();
    let mut app = show(1.0, || text("Large").font_size(16.0));
    app.set_text_scale(2.0);
    app.set_bold_text(true);
    assert_eq!(draw(), here);
    let there = std::thread::spawn(draw).join().expect("an image");
    assert_eq!(there, here);
    let ink = here
        .pixels()
        .iter()
        .skip(3)
        .step_by(4)
        .filter(|alpha| **alpha > 128)
        .count();
    assert!(ink > 200, "{ink}");
}

#[test]
fn a_text_on_a_dark_ground_is_as_light_as_that_of_an_element() {
    let color = light_dark(INK, Rgba::rgb(240, 240, 230));
    let style = TextStyle::new(15.0).text_align_vertical(TextAlign::Start);
    let dark = |element: Element| {
        let mut app = Headless::new(SIZE[0], SIZE[1], 3.0, || {
            column().fill().align(crate::Align::Start).child(element)
        });
        app.set_background(Rgba::rgb(10, 14, 20));
        app.set_appearance(crate::Appearance::Dark);
        app.picture()
    };
    let own = canvas(move |canvas| canvas.text("Low tide", [0.0, 0.0], style, color()));
    let own = dark(own.size(SIZE[0], SIZE[1]));
    let element = dark(text("Low tide").font_size(15.0).color(color));
    assert!(most_apart(&own, &element) <= 2);
}

#[test]
#[cfg_attr(
    not(target_vendor = "apple"),
    ignore = "it is about the fonts of an iPhone"
)]
fn a_font_of_the_app_is_that_of_its_canvases_also_in_the_background() {
    let write = |canvas: &mut Canvas| canvas.text("Harbor", [2.0, 20.0], 16.0, INK);
    let config = Config {
        font: Some(&FontFamily::SERIF),
        ..Config::default()
    };
    let image = signal(None);
    let mut app = Headless::launch(|| {
        run(config, move || {
            spawn(async move {
                let made = background(move || images::draw([120.0, 30.0], 2.0, write));
                image.set(Some(made.await));
            });
            canvas(write).size(120.0, 30.0)
        })
    });
    app.settle();
    let serif = TextStyle::new(16.0).font(&FontFamily::SERIF);
    let own = images::draw([120.0, 30.0], 2.0, move |canvas| {
        canvas.text("Harbor", [2.0, 20.0], serif, INK);
    });
    assert_eq!(image.get(), Some(own.clone()));
    assert_eq!(images::draw([120.0, 30.0], 2.0, write), own);
    let _none = Headless::new(9.0, 9.0, 1.0, column);
    environment::set_font(None);
    assert_ne!(images::draw([120.0, 30.0], 2.0, write), own);
}

#[test]
fn what_is_written_on_a_canvas_is_read_until_it_has_a_label() {
    let level = signal(75);
    let ring = move |canvas: &mut Canvas| {
        canvas.fill(&Path::circle([20.0, 20.0], 15.0), RED);
        canvas.fade(0.8, |canvas| {
            canvas.text(format!("{}%", level.get()), [10.0, 20.0], 12.0, INK);
        });
        canvas.text("of the way", [2.0, 36.0], 9.0, INK);
        canvas.text("far away", [900.0, 36.0], 9.0, INK);
    };
    let silent = |canvas: &mut Canvas| canvas.fill(&Path::circle([9.0; 2], 5.0), RED);
    let app = show(1.0, move || {
        let ring = || canvas(ring).size(60.0, 40.0);
        let button = column().child(ring()).on_tap(|| {});
        column()
            .child(ring())
            .child(ring().accessibility_label("Way").accessibility_value("75%"))
            .child(ring().accessibility_hidden())
            .child(canvas(silent).size(20.0, 20.0))
            .child(button)
    });
    assert_eq!(app.read(), ["75%, of the way", "Way", "75%, of the way"]);
    let roles = app.elements().into_iter().map(|element| element.role);
    assert!(roles.eq([Role::Image, Role::Image, Role::Button]));
    level.set(80);
    assert!(app.find("80%").is_some());
}

#[test]
fn a_text_that_was_cut_shows_more_in_a_wider_canvas() {
    let width = signal(40.0);
    let write = |canvas: &mut Canvas| canvas.text("Harbor wall", [2.0, 20.0], 16.0, INK);
    let mut app = show(1.0, move || {
        let drawn = canvas(write).width(move || width.get()).height(30.0);
        column().align(crate::Align::Start).child(drawn)
    });
    let cut = ink_of(&app.picture(), 1.0);
    width.set(150.0);
    app.settle();
    let whole = ink_of(&app.picture(), 1.0);
    assert!(cut.w <= 40.0 && whole.w > 70.0, "{cut:?} and {whole:?}");
}

#[test]
fn a_canvas_is_drawn_once_for_what_its_texts_need() {
    let draws = Rc::new(Cell::new(0));
    let seen = Rc::clone(&draws);
    let mut app = show(3.0, move || {
        let drawn = canvas(move |canvas| {
            seen.set(seen.get() + 1);
            canvas.text("Harbor", [10.0, 30.0], 16.0, INK);
        });
        drawn.fill()
    });
    app.advance(0.1);
    assert_eq!(draws.get(), 1);
}

#[test]
fn a_text_is_measured_for_the_display_it_is_on_though_that_changed_out_of_sight() {
    let (first, gone) = (signal(0), signal(0.0));
    let widths = Rc::new(RefCell::new(Vec::new()));
    let measured = Rc::clone(&widths);
    let mut app = show(2.0, move || {
        let draw = move |canvas: &mut Canvas| {
            let numbers = first.get()..first.get() + 20;
            let widths = numbers.map(|number| canvas.measure_text(number, 11.3)[0]);
            *measured.borrow_mut() = widths.collect();
        };
        let sign = canvas(draw).size(100.0, 40.0).shrink(0.0);
        let above = row().height(5_000.0).shrink(0.0);
        scroll().fill().position(gone).child(above).child(sign)
    });
    app.settle();
    let before = widths.borrow().clone();
    app.set_display_scale(1.0);
    first.set(1);
    first.set(0);
    app.set_display_scale(2.0);
    gone.set(5_000.0);
    app.settle();
    assert_eq!(*widths.borrow(), before);
}

#[test]
fn texts_out_of_sight_or_of_odd_numbers_do_no_harm() {
    let nothing = drawn(1.0, |canvas| {
        let zero = canvas.size()[0] - SIZE[0];
        let values = [
            zero / zero,
            1.0 / zero,
            -1.0 / zero,
            1e30,
            f32::MIN,
            -500.0,
            5_000.0,
        ];
        for value in values {
            canvas.text("Harbor", [value, 20.0], 16.0, INK);
            canvas.text("Harbor", [20.0, value], 16.0, INK);
        }
        canvas.text("", [20.0, 20.0], 16.0, INK);
        canvas.text(" \n ", [20.0, 20.0], 16.0, INK);
        canvas.text(None::<&str>, [20.0, 20.0], 16.0, INK);
    });
    assert!(
        nothing
            .pixels()
            .chunks_exact(4)
            .all(|texel| *texel == NOTHING)
    );
    drawn(1.0, |canvas| {
        let zero = canvas.size()[0] - SIZE[0];
        for value in [zero, -1.0, zero / zero, 1.0 / zero, 3_000.0] {
            let style = TextStyle::new(12.0);
            canvas.text("Harbor", [9.0, 9.0], value, INK);
            canvas.text("Harbor wall", [9.0, 9.0], style.max_width(value), INK);
            canvas.text("Harbor", [9.0, 9.0], style.letter_spacing(value), INK);
            canvas.text("Harbor\nwall", [9.0, 9.0], style.line_height(value), INK);
        }
    });
}

#[test]
fn a_long_text_takes_no_more_memory_than_the_canvas() {
    let lines: Vec<String> = (0..20_000).map(|line| format!("Line {line}")).collect();
    let lines = lines.join("\n");
    let wide = "Harbor ".repeat(20_000);
    let shown = signal(0.0_f32);
    let mut app = show(1.0, move || {
        let drawn = canvas(move |canvas| {
            let style = TextStyle::new(16.0).text_align_vertical(TextAlign::Start);
            canvas.text(&lines, [5.0, -shown.get()], style, INK);
            canvas.text(&wide, [-shown.get(), 70.0], 16.0, RED);
        });
        drawn.fill()
    });
    let mut last = app.picture();
    for by in [1_000.0, 100_000.0, 1_000.0] {
        shown.set(by);
        app.advance(0.01);
        let picture = app.picture();
        assert!(most_apart(&picture, &last) > 100, "it goes on at {by}");
        last = picture;
    }
    assert!(app.scene().images.bytes() <= 200 * 80 * 4);
}

#[test]
fn texts_of_a_canvas_that_grew_are_as_large_once_it_is_described_again() {
    let sign = || {
        let drawn = canvas(|canvas| canvas.text("Harbor", [2.0, 20.0], 9.0, INK));
        drawn.size(60.0, 30.0).scale(2.0)
    };
    let node = Node::new(sign());
    let mut app = show(1.0, move || column().padding(20.0).node(node));
    app.advance(0.5);
    let before = app.picture();
    node.describe(sign());
    app.advance(0.5);
    assert_eq!(most_apart(&before, &app.picture()), 0);
}
