//! Texts as tall as their font, and what has room for a number of their rows.

use aratu_scene::{Rect, Scene};

use super::marks::shown;
use crate::host::flush;
use crate::{
    Align, Element, Headless, Signal, TextAlign, column, horizontal_scroll, mount, rich, row,
    scroll, signal, span, text, text_area,
};

fn heights(app: &Headless) -> Vec<f32> {
    let elements = app.elements();
    elements.iter().map(|element| element.frame[3]).collect()
}

fn in_a_column(children: Vec<Element>) -> impl FnOnce() -> Element {
    || column().fill().children(children)
}

fn letters(app: &Headless) -> usize {
    let layers = app.scene().layers().iter();
    let letters = layers.flat_map(|layer| layer.glyphs.rects().iter());
    letters.filter(|rect| rect.w > 0.0).count()
}

fn is_whole(pixels: f32) -> bool {
    (pixels - pixels.round()).abs() < 0.001
}

#[test]
fn a_text_takes_the_rows_of_its_font_up_to_a_whole_pixel() {
    for scale in [1.0, 2.0, 3.0] {
        let one = text("Tide").font_size(17.0);
        let ten = text(["Tide"; 10].join("\n")).font_size(17.0);
        let app = Headless::new(300.0, 800.0, scale, in_a_column(vec![one, ten]));
        let [one, ten] = heights(&app)[..] else {
            panic!("two texts");
        };
        assert!(is_whole(one * scale) && is_whole(ten * scale));
        assert!(ten > 11.0 * 17.0 && ten < 12.5 * 17.0, "{ten}");
        assert!(one >= ten / 10.0 && one < ten / 10.0 + 1.0 / scale + 0.001);
    }
}

#[test]
fn an_area_has_room_for_whole_rows_of_its_font() {
    for user_scale in [1.0, 1.3] {
        for rows in [1, 2, 3] {
            let written = ["Tide"; 3][..rows as usize].join("\n");
            let (empty, full) = (signal(String::new()), signal(["Tide"; 9].join("\n")));
            let text = text(written).font_size(16.0);
            let least = text_area(empty).placeholder("Notes").min_lines(rows);
            let most = text_area(full).max_lines(rows);
            let areas = [least, most].map(|area| area.font_size(16.0));
            let [least, most] = areas;
            let page = in_a_column(vec![text, least, most]);
            let mut app = Headless::new(300.0, 800.0, 3.0, page);
            app.set_text_scale(user_scale);
            let [text, least, most] = heights(&app)[..] else {
                panic!("a text and two areas");
            };
            assert_eq!([least, most], [text; 2], "{rows} rows at {user_scale}");
        }
    }
}

fn rects_of_letters(app: &Headless) -> Vec<Rect> {
    let layers = app.scene().layers().iter();
    let letters = layers.flat_map(|layer| layer.glyphs.rects().iter());
    letters.filter(|rect| rect.w > 0.0).copied().collect()
}

fn tops_of_letters(root: impl FnOnce() -> Element) -> Vec<f32> {
    let app = Headless::new(200.0, 200.0, 2.0, root);
    rects_of_letters(&app).iter().map(|rect| rect.y).collect()
}

fn letter(align: TextAlign) -> Element {
    let letter = text("H").font_size(16.0).line_height(20.0);
    letter.text_align_vertical(align)
}

#[test]
fn a_text_stands_where_it_is_asked_to_in_a_taller_element() {
    let top = |align, height: Option<f32>| {
        let own = match height {
            Some(height) => letter(align).height(height),
            None => letter(align),
        };
        let line = row().height(60.0).child(own);
        tops_of_letters(|| column().fill().child(line))[0]
    };
    let start = top(TextAlign::Start, None);
    assert_eq!(top(TextAlign::Center, None), start + 20.0, "stretched");
    assert_eq!(top(TextAlign::End, None), start + 40.0);
    assert_eq!(top(TextAlign::Center, Some(31.0)), start + 5.5);
    assert_eq!(top(TextAlign::Center, Some(12.0)), start, "it has no room");
}

#[test]
#[cfg_attr(
    not(target_vendor = "apple"),
    ignore = "it is about the fonts of an iPhone"
)]
fn lines_that_snap_to_the_last_one_are_whole_pixels_apart_from_it() {
    let lines = || text(["H"; 9].join("\n")).font_size(16.0).line_height(20.3);
    let tops = |lines: Element| tops_of_letters(|| column().fill().child(lines));
    let (plain, snapped) = (tops(lines()), tops(lines().snap_lines_to_last()));
    assert_eq!(snapped[8], plain[8]);
    let above = snapped.iter().rev().map(|top| snapped[8] - top);
    let whole = (0..9).map(|line| (line as f32 * 40.6).floor() / 2.0);
    assert!(above.eq(whole), "{snapped:?}");
    assert_ne!(snapped, plain);
}

#[test]
fn letters_that_snap_are_whole_pixels_apart_at_each_scale() {
    let letters = text("nnnnnnnn").font_size(15.3).snap_letters();
    let mut scene = Scene::new();
    mount(
        &mut scene,
        column().fill().child(letters),
        300.0,
        200.0,
        2.0,
    );
    for scale in [2.0, 2.625, 3.0, 2.0] {
        flush::flush(&mut scene, 300.0, 200.0, scale);
        let layers = scene.layers().iter();
        let letters = layers.flat_map(|layer| layer.glyphs.rects().iter());
        let shown = letters.filter(|rect| rect.w > 0.0);
        let starts: Vec<f32> = shown.map(|rect| rect.x * scale).collect();
        let apart = starts.windows(2).map(|pair| (pair[1] - pair[0]).round());
        let apart: Vec<f32> = apart.collect();
        assert_eq!(apart, [apart[0]; 7], "at {scale}");
        let off = starts.iter().map(|start| (start - start.round()).abs());
        assert!(off.fold(0.0, f32::max) < 0.01, "{starts:?} at {scale}");
    }
}

#[test]
fn a_text_of_optimal_lines_has_room_for_all_of_them() {
    let shown_in = |width: f32| {
        let lines = column().width(width).align(Align::Start);
        let lines = lines.child(
            text(WORDS)
                .font_size(16.0)
                .line_height(20.0)
                .optimal_line_breaks(),
        );
        Headless::new(900.0, 400.0, 2.0, in_a_column(vec![lines]))
    };
    let whole = shown_in(900.0).elements()[0].frame[2];
    for width in (90..400).step_by(7).map(|width| width as f32) {
        let app = shown_in(width);
        let [_, top, wide, tall] = app.elements()[0].frame;
        assert!((wide - whole.min(width)).abs() < 0.51, "{wide} in {width}");
        let layers = app.scene().layers().iter();
        let letters = layers.flat_map(|layer| layer.glyphs.rects().iter());
        let bottom = letters.fold(0.0, |bottom, rect| f32::max(bottom, rect.y + rect.h));
        let last_row = top + tall - 20.0..top + tall + 0.1;
        assert!(
            last_row.contains(&bottom),
            "{bottom} in {last_row:?}, {width}"
        );
    }
}

const WORDS: &str = "The crabs climb the roots of the mangroves when the tide comes in";

// The right side of the last letter of each row.
fn ends_of_rows(app: &Headless) -> Vec<f32> {
    let layers = app.scene().layers().iter();
    let letters = layers.flat_map(|layer| layer.glyphs.rects().iter());
    let letters = letters.filter(|rect| rect.w > 0.0);
    let mut rows = std::collections::BTreeMap::<i32, f32>::new();
    for letter in letters {
        let row = ((letter.y + letter.h / 2.0) / 40.0) as i32;
        let end = rows.entry(row).or_default();
        *end = end.max(letter.x + letter.w);
    }
    rows.into_values().collect()
}

#[test]
fn the_lines_of_a_justified_text_follow_its_width() {
    let width = signal(180.0);
    let words = text(WORDS).font_size(16.0).line_height(40.0).justified();
    let page = column().width(move || width.get()).child(words);
    let mut app = Headless::new(300.0, 400.0, 2.0, move || page);
    for wide in [180.0, 181.0, 179.0, 150.0] {
        width.set(wide);
        app.settle();
        let rows = ends_of_rows(&app);
        let (last, others) = rows.split_last().expect("rows");
        assert!(others.len() > 1 && *last < wide - 5.0, "{rows:?}");
        assert!(
            others.iter().all(|end| (end - wide).abs() < 2.0),
            "{rows:?}"
        );
    }
}

#[test]
fn a_text_without_an_ellipsis_ends_after_its_last_whole_word() {
    let shown = |cut: fn(Element) -> Element| {
        let words = text(WORDS).font_size(16.0).line_height(40.0);
        let page = column().width(150.0).child(cut(words));
        ends_of_rows(&Headless::new(300.0, 400.0, 2.0, move || page))
    };
    let whole = shown(|words| words);
    let cut = shown(|words| words.max_lines(2).without_ellipsis());
    assert_eq!(cut, whole[..2]);
    assert_ne!(shown(|words| words.max_lines(2)), cut);
    assert_eq!(shown(|words| words.max_lines(9).without_ellipsis()), whole);
}

#[test]
fn letters_wider_than_their_element_show_where_that_is_out_of_sight() {
    let at = signal(0.0);
    let narrow = text("MMMMM").font_size(40.0).width(2.0).shrink(0.0);
    let page = horizontal_scroll().size(100.0, 300.0).position(at);
    let page = page.child(narrow).child(row().width(900.0).shrink(0.0));
    let mut app = Headless::new(300.0, 300.0, 1.0, in_a_column(vec![page]));
    assert_eq!(letters(&app), 5);
    at.set(20.0);
    app.settle();
    assert_eq!(letters(&app), 5, "a third of each is in sight");
    at.set(200.0);
    app.settle();
    assert_eq!(letters(&app), 0);
}

#[test]
fn letters_taller_than_their_line_show_where_that_is_out_of_sight() {
    let drawn = |rows: usize, above: f32, at: f64| {
        let low = text(vec!["M"; rows].join("\n")).font_size(120.0);
        let page = scroll().size(300.0, 60.0).position(signal(at));
        let page = page.child(row().height(above).shrink(0.0));
        let page = page.child(low.line_height(10.0).shrink(0.0));
        let page = page.child(row().height(900.0).shrink(0.0));
        letters(&Headless::new(300.0, 300.0, 1.0, in_a_column(vec![page])))
    };
    assert_eq!(drawn(1, 80.0, 0.0), 1, "its line is under the view");
    assert_eq!(drawn(1, 80.0, 105.0), 1, "its line is over the view");
    assert_eq!(drawn(1, 400.0, 0.0), 0);
    assert!((2..9).contains(&drawn(9, 80.0, 0.0)), "those that reach it");
}

#[test]
fn letters_in_the_middle_of_an_element_stay_on_the_baseline_of_their_row() {
    let line = || {
        let tall = letter(TextAlign::Center).height(60.0);
        let line = row().align(Align::Baseline).child(tall);
        column().fill().child(line.child(letter(TextAlign::Start)))
    };
    let tops = tops_of_letters(line);
    assert_eq!(tops, [tops[0]; 2]);
}

#[test]
fn lines_under_a_text_of_many_rows_go_with_them() {
    let position = signal(0.0);
    let open = || {
        let words = span("under line ".repeat(60)).underline();
        let page = scroll().position(position).child(rich([words]));
        Headless::new(200.0, 100.0, 1.0, move || page)
    };
    let mut app = open();
    let places = [0.0, 45.0, 130.0, 60.0, 0.0];
    let seen = places.map(|at| {
        position.set(at);
        app.settle();
        shown(app.scene())
    });
    for (at, seen) in places.into_iter().zip(seen) {
        position.set(at);
        let mut anew = open();
        anew.settle();
        assert!(seen == shown(anew.scene()), "at {at}");
    }
}

fn under(height: Signal<f32>) -> Element {
    let aligns = [TextAlign::Start, TextAlign::Center, TextAlign::End];
    let boxed = aligns.into_iter().flat_map(|align| {
        let boxed = move |height| letter(align).height(height).padding(3.3);
        [26.0, 30.4, 41.0].map(boxed)
    });
    let low = text("Two\nrows").font_size(16.0).line_height(9.0);
    column()
        .fill()
        .child(row().height(move || height.get()))
        .children(boxed)
        .child(low.shrink(0.0))
}

#[test]
fn texts_that_are_pushed_down_lie_as_in_a_new_page() {
    let heights = [10.4, 33.0, 57.7, 0.0, 10.4];
    for scale in [1.0, 2.0, 2.625, 3.0] {
        let above = signal(20.0);
        let mut app = Headless::new(200.0, 600.0, scale, move || under(above));
        let pushed = heights.map(|height| {
            above.set(height);
            app.settle();
            rects_of_letters(&app)
        });
        let new = heights.map(|height| {
            let app = Headless::new(200.0, 600.0, scale, move || under(signal(height)));
            rects_of_letters(&app)
        });
        assert_eq!(pushed, new, "at {scale}");
        assert_eq!(new[0].len(), 9 + "Tworows".len());
    }
}

#[test]
fn a_text_in_the_middle_is_as_far_from_the_edge_wherever_its_element_is() {
    for scale in [2.0, 2.625, 3.0] {
        let above = signal(0.0);
        let mut app = Headless::new(200.0, 900.0, scale, move || under(above));
        let mut pixels_in = |height: usize| {
            above.set(height as f32 / scale);
            app.settle();
            let letters = rects_of_letters(&app).into_iter();
            let boxes = app.elements().into_iter().map(|element| element.frame[1]);
            let pixels_in = letters.zip(boxes).take(9);
            let pixels_in = pixels_in.map(|(letter, top)| ((letter.y - top) * scale).round());
            pixels_in.collect::<Vec<f32>>()
        };
        let first = pixels_in(0);
        assert!((1..900).all(|height| pixels_in(height) == first));
    }
}
