use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use aratu_fonts::{Design, Source, Step, Which};
use aratu_scene::LayerId;
use unicode_segmentation::UnicodeSegmentation;

use super::*;

fn mask(ink: Ink) -> GlyphStyle {
    match ink {
        Ink::Mask(glyph) => glyph,
        Ink::Color(_) => panic!("a color glyph"),
    }
}

const STYLE: TextStyle = TextStyle {
    family: None,
    size: 16.0,
    line_height: 20.0,
    color: Rgba::BLACK,
    weight: Weight::REGULAR,
    italic: false,
    align: Align::Start,
    max_lines: None,
    letter_spacing: 0.0,
    tabular: false,
};

fn inks(system: &mut TextSystem, paragraph: &Paragraph, scene: &mut Scene) -> Vec<(Rect, Ink)> {
    inks_at(2.0, system, paragraph, scene)
}

fn inks_at(
    scale: f32,
    system: &mut TextSystem,
    paragraph: &Paragraph,
    scene: &mut Scene,
) -> Vec<(Rect, Ink)> {
    let mut out = Vec::new();
    system.emit(paragraph, 0..paragraph.rows(), scale, scene, &mut out);
    out.iter().map(|glyph| (glyph.rect, glyph.ink)).collect()
}

fn emitted(
    system: &mut TextSystem,
    paragraph: &Paragraph,
    scene: &mut Scene,
) -> Vec<(Rect, GlyphStyle)> {
    let inks = inks(system, paragraph, scene).into_iter();
    inks.map(|(rect, ink)| (rect, mask(ink))).collect()
}

fn glyphs(system: &mut TextSystem, scene: &mut Scene, text: &str) -> Vec<(Rect, GlyphStyle)> {
    let paragraph = system.paragraph(text, STYLE);
    emitted(system, &paragraph, scene)
}

fn first_glyph_x(system: &mut TextSystem, paragraph: &Paragraph) -> f32 {
    emitted(system, paragraph, &mut Scene::new())
        .first()
        .expect("a visible glyph")
        .0
        .x
}

/// Puts what a label emitted in a layer of its own, as the host does.
fn shown(scene: &mut Scene, inks: &[(Rect, Ink)]) -> LayerId {
    let layer = scene.push_layer();
    for (rect, ink) in inks {
        match ink {
            Ink::Mask(style) => drop(scene[layer].glyphs.insert(*rect, *style)),
            Ink::Color(style) => drop(scene[layer].pictures.insert(*rect, *style)),
        }
    }
    layer
}

/// The texels of every glyph a layer draws.
fn texels(scene: &Scene, layer: LayerId) -> Vec<Vec<u8>> {
    let across = scene.atlas.size().0 as usize;
    let styles = scene[layer].glyphs.styles().iter();
    styles
        .map(|style| {
            let [x, y, width, height] = style.atlas.map(usize::from);
            let rows = (y..y + height).map(|row| &scene.atlas.pixels()[row * across + x..]);
            rows.flat_map(|row| &row[..width]).copied().collect()
        })
        .collect()
}

/// A text system that looks in every font of the system for what the interface font lacks.
fn with_every_font() -> TextSystem {
    TextSystem::new().with_platform(Platform {
        installed: Some(aratu_fonts::installed),
        ..Platform::default()
    })
}

/// A text system that reads the pictures of color glyphs.
#[cfg(target_vendor = "apple")]
fn with_pictures() -> TextSystem {
    with_every_font().with_picture_decoder(|png, [width, height]| {
        let size = aratu_image::Size::Covering(width, height);
        aratu_image::decode(png, size, None).ok()
    })
}

fn sized(size: f32, weight: Weight) -> TextStyle {
    TextStyle {
        weight,
        ..TextStyle::new(size, Rgba::BLACK)
    }
}

#[test]
fn seven_styles_of_latin_text_are_all_drawn_on_a_dense_display() {
    let mut system = TextSystem::new();
    let mut scene = Scene::new();
    let text: String = (0..3)
        .flat_map(|shift| (33_u8..127).map(move |c| (c - 33 + shift * 31) % 94 + 33))
        .map(char::from)
        .collect();
    let styles = [
        (34.0, Weight::BOLD),
        (22.0, Weight::BOLD),
        (17.0, Weight::SEMIBOLD),
        (17.0, Weight::REGULAR),
        (15.0, Weight::REGULAR),
        (13.0, Weight::REGULAR),
        (11.0, Weight::MEDIUM),
    ];

    for (size, weight) in styles {
        let paragraph = system.paragraph(&text, sized(size, weight));
        let out = inks_at(3.0, &mut system, &paragraph, &mut scene);
        assert_eq!(out.len(), text.len(), "{size} points, weight {}", weight.0);
        shown(&mut scene, &out);
    }
    let (width, height) = scene.atlas.size();
    assert!(width == 1024 && height > 256, "{width} by {height}");
}

#[test]
fn a_dense_display_takes_two_offsets_of_a_glyph_and_others_four() {
    let offsets = |scale: f32, text: &str| {
        let mut system = with_every_font();
        let paragraph = system.paragraph(text, STYLE);
        let out = inks_at(scale, &mut system, &paragraph, &mut Scene::new());
        assert_eq!(out.len(), text.chars().count());
        system.rasters.len()
    };

    for text in ["i", "ו"].map(|letter| letter.repeat(24)) {
        assert_eq!(offsets(2.0, &text), 4, "{text}");
        assert_eq!(offsets(2.625, &text), 2, "{text}");
        assert_eq!(offsets(3.0, &text), 2, "{text}");
    }
}

#[test]
fn glyphs_no_layer_draws_leave_when_the_atlas_fills_up() {
    let mut system = TextSystem::new();
    let mut scene = Scene::new();
    let kept = system.paragraph("Kept crab", STYLE);
    let kept = inks(&mut system, &kept, &mut scene);
    let kept = shown(&mut scene, &kept);
    let before = texels(&scene, kept);
    let mut last = None;

    for step in 0..400_u16 {
        let size = 12.0 + f32::from(step) / 8.0;
        let paragraph = system.paragraph("Shell 0123", sized(size, Weight::REGULAR));
        let out = inks(&mut system, &paragraph, &mut scene);
        assert_eq!(out.len(), 9, "at {size} points");
        if let Some(last) = last.replace(shown(&mut scene, &out)) {
            scene.remove_layer(last);
        }
    }

    assert!(scene.atlas.generation() > 2, "packed more than once");
    assert_eq!(scene.atlas.size(), (1024, 2048), "one label at a time");
    assert_eq!(texels(&scene, kept), before);
    let again = system.paragraph("Kept", STYLE);
    let again = emitted(&mut system, &again, &mut scene);
    let styles = scene[kept].glyphs.styles();
    for ((_, style), kept) in again.iter().zip(styles) {
        assert_eq!(style.atlas, kept.atlas, "known where it is now");
    }
}

#[test]
#[ignore = "prints counts and timings, as time_the_first_label"]
fn time_a_screen_of_latin_text() {
    let text = include_str!("../../../README.md");
    for scale in [2.0, 3.0] {
        let mut system = TextSystem::new();
        let mut scene = Scene::new();
        let mut out = Vec::new();
        let mut spent = std::time::Duration::ZERO;
        let mut drawn = 0;
        for (size, weight) in [
            (28.0, Weight::BOLD),
            (17.0, Weight::SEMIBOLD),
            (16.0, Weight::REGULAR),
            (13.0, Weight::REGULAR),
        ] {
            for line in text.lines().take(60) {
                let mut paragraph = system.paragraph(line, sized(size, weight));
                system.set_width(&mut paragraph, Some(360.0));
                let start = std::time::Instant::now();
                system.emit(&paragraph, 0..paragraph.rows(), scale, &mut scene, &mut out);
                spent += start.elapsed();
                drawn += out.len();
                let out: Vec<_> = out.iter().map(|glyph| (glyph.rect, glyph.ink)).collect();
                shown(&mut scene, &out);
            }
        }
        println!(
            "{scale}x: {drawn} glyphs from {} rasters, {} rows, {spent:?}",
            system.rasters.len(),
            scene.atlas.used_height()
        );
    }
}

#[test]
fn a_glyph_larger_than_any_atlas_leaves_the_rest_of_the_label() {
    let mut system = TextSystem::new();
    let paragraph = system.paragraph(".W.", sized(3_000.0, Weight::REGULAR));

    let out = inks(&mut system, &paragraph, &mut Scene::new());

    assert_eq!(out.len(), 2, "both periods");
}

#[cfg(target_os = "macos")]
#[test]
fn color_glyphs_no_layer_shows_leave_past_their_budget() {
    let mut system = with_pictures();
    let mut scene = Scene::new();
    let kept = system.paragraph("🦀", STYLE);
    let kept = inks(&mut system, &kept, &mut scene);
    shown(&mut scene, &kept);
    let mut last = None;

    for size in 40..120_u8 {
        let paragraph = system.paragraph("🎉🎊", sized(f32::from(size), Weight::REGULAR));
        let out = inks(&mut system, &paragraph, &mut scene);
        assert_eq!(out.len(), 2);
        if let Some(last) = last.replace(shown(&mut scene, &out)) {
            scene.remove_layer(last);
        }
        assert!(scene.images.bytes() <= (4 << 20) + 2 * 4 * 240 * 240);
    }

    let Ink::Color(crab) = kept[0].1 else {
        panic!("a color glyph")
    };
    assert!(scene.images.slot(crab.image).is_some());
    assert_eq!(system.rasters.color_bytes(), scene.images.bytes());
}

#[test]
fn bold_text_is_wider_and_has_rasters_of_its_own() {
    let mut system = TextSystem::new();
    let mut scene = Scene::new();
    let regular = system.paragraph("Hello crab", STYLE);
    let bold = system.paragraph(
        "Hello crab",
        TextStyle {
            weight: Weight::BOLD,
            ..STYLE
        },
    );

    assert!(
        bold.extent().0 > regular.extent().0,
        "bold strokes take room"
    );
    let regular = emitted(&mut system, &regular, &mut scene);
    let bold = emitted(&mut system, &bold, &mut scene);
    assert_eq!(regular.len(), bold.len());
    assert_ne!(regular[0].1.atlas, bold[0].1.atlas, "another raster");
}

#[test]
fn letters_are_spread_by_as_many_points_at_any_size() {
    let mut system = TextSystem::new();
    for size in [12.0, 20.0, 34.0] {
        let style = TextStyle::new(size, Rgba::BLACK);
        let spread = TextStyle {
            letter_spacing: 2.0,
            ..style
        };
        let [plain, spread] =
            [style, spread].map(|style| system.paragraph("spread", style).extent().0);
        assert!((spread - plain - 12.0).abs() <= 1.0, "{plain} to {spread}");
    }
}

#[test]
fn tabular_figures_are_all_as_wide() {
    let mut system = TextSystem::new();
    let style = TextStyle {
        tabular: true,
        ..STYLE
    };
    let numbers = ["111111111", "000000000", "747474747"];
    let widths = numbers.map(|number| system.paragraph(number, style).extent().0);
    assert_eq!(widths, [widths[0]; 3]);
    let widths = numbers.map(|number| system.paragraph(number, STYLE).extent().0);
    if cfg!(target_os = "macos") {
        assert!(widths[0] < widths[1], "the system's ones are narrow");
    }
}

#[test]
fn each_weight_shapes_a_word_of_its_own() {
    let mut system = TextSystem::new();
    system.paragraph("crab", STYLE);
    let known = system.words.len();

    system.paragraph(
        "crab",
        TextStyle {
            weight: Weight::BOLD,
            ..STYLE
        },
    );

    assert_eq!(system.words.len(), known + 1);
}

#[test]
fn aligned_lines_take_the_room_left_in_the_width() {
    let mut system = TextSystem::new();
    let aligned = |system: &mut TextSystem, align| {
        let mut paragraph = system.paragraph("Hi", TextStyle { align, ..STYLE });
        system.set_width(&mut paragraph, Some(200.0));
        paragraph
    };
    let start = aligned(&mut system, Align::Start);
    let center = aligned(&mut system, Align::Center);
    let end = aligned(&mut system, Align::End);
    let room = 200.0 - start.extent().0;

    let start = first_glyph_x(&mut system, &start);
    let center = first_glyph_x(&mut system, &center);
    let end = first_glyph_x(&mut system, &end);

    assert!(
        (center - start - room / 2.0).abs() <= 1.0,
        "{start} {center}"
    );
    assert!((end - start - room).abs() <= 1.0, "{start} {end}");
}

#[test]
fn max_lines_cuts_wrapped_text_with_an_ellipsis() {
    let mut system = TextSystem::new();
    let style = TextStyle {
        max_lines: Some(2),
        ..STYLE
    };
    let mut paragraph = system.paragraph("one two three four five six seven", style);
    let (unwrapped, height) = paragraph.extent();

    system.set_width(&mut paragraph, Some(unwrapped / 3.0));

    let (width, cut) = paragraph.extent();
    assert_eq!(cut, 2.0 * height, "two lines");
    assert!(width <= unwrapped / 3.0, "{width} fits");
    let lines = &paragraph.lines;
    assert!(lines.ellipsized());
}

#[test]
fn max_lines_counts_lines_made_by_line_endings() {
    let mut system = TextSystem::new();
    let style = TextStyle {
        max_lines: Some(2),
        ..STYLE
    };

    let paragraph = system.paragraph("a\nb\nc", style);

    assert_eq!(paragraph.extent().1, 40.0, "two lines of 20");
    let lines = &paragraph.lines;
    assert!(lines.ellipsized());
}

#[test]
fn text_that_fits_in_its_lines_has_no_ellipsis() {
    let mut system = TextSystem::new();
    let style = TextStyle {
        max_lines: Some(1),
        ..STYLE
    };
    let mut paragraph = system.paragraph("short", style);
    let plain = system.paragraph("short", STYLE);

    system.set_width(&mut paragraph, Some(200.0));

    assert_eq!(paragraph.extent(), plain.extent());
    let lines = &paragraph.lines;
    assert!(!lines.ellipsized());
}

#[test]
fn a_single_line_cut_ends_with_one_more_glyph_than_it_keeps() {
    let mut system = TextSystem::new();
    let mut scene = Scene::new();
    let style = TextStyle {
        max_lines: Some(1),
        ..STYLE
    };
    let mut paragraph = system.paragraph("abcdefghij", style);
    let (unwrapped, _) = paragraph.extent();

    system.set_width(&mut paragraph, Some(unwrapped / 2.0));

    let glyphs = emitted(&mut system, &paragraph, &mut scene);
    assert!(
        glyphs.len() > 1 && glyphs.len() < 10,
        "{} glyphs",
        glyphs.len()
    );
    assert!(paragraph.extent().0 <= unwrapped / 2.0);
}

#[test]
fn the_narrowest_width_is_the_widest_word() {
    let mut system = TextSystem::new();
    let mut paragraph = system.paragraph("a wide crab", STYLE);
    let (wide, _) = system.measure("wide", STYLE, None);
    let (crab, _) = system.measure("crab", STYLE, None);

    let narrowest = paragraph.min_width();
    system.set_width(&mut paragraph, Some(narrowest));

    assert_eq!(narrowest, wide.max(crab));
    assert_eq!(
        paragraph.extent().1,
        60.0,
        "one word a line, \"a wide\" does not fit"
    );
}

#[test]
fn right_to_left_text_also_reports_its_widest_word() {
    let mut system = with_every_font();
    let paragraph = system.paragraph("שלום עולם", STYLE);

    let narrowest = paragraph.min_width();
    assert!(
        narrowest > 0.0 && narrowest < paragraph.extent().0,
        "{narrowest}"
    );
}

#[test]
fn a_caret_stands_between_the_glyphs_around_its_byte() {
    let mut system = TextSystem::new();
    let paragraph = system.paragraph("crab", STYLE);
    let (width, _) = paragraph.extent();
    let (cr, _) = system.measure("cr", STYLE, None);
    let caret = |byte: usize| paragraph.caret("crab", byte.into());

    let middle = caret(2);

    assert_eq!(caret(0), [0.0, 0.0, 20.0]);
    assert!(
        (middle[0] - cr).abs() < 0.5,
        "{middle:?} against {cr}, give or take the kerning of r and a"
    );
    assert!((caret(4)[0] - width).abs() < 0.01, "at the end");
}

#[test]
fn an_empty_paragraph_has_a_caret_at_its_start() {
    let mut system = TextSystem::new();
    let paragraph = system.paragraph("", STYLE);
    assert_eq!(paragraph.caret("", 0.into()), [0.0, 0.0, 20.0]);
    assert_eq!(paragraph.position_at("", 50.0, 50.0), 0.into());
}

#[test]
fn a_point_maps_to_the_nearest_byte_and_back() {
    let mut system = TextSystem::new();
    let paragraph = system.paragraph("crab", STYLE);
    let [x, _, _] = paragraph.caret("crab", 2.into());
    let at = |x: f32| paragraph.position_at("crab", x, 10.0).byte;

    assert_eq!((at(x + 0.5), at(x - 0.5)), (2, 2));
    assert_eq!((at(-5.0), at(500.0)), (0, 4));
}

#[test]
fn carets_follow_the_rows_a_text_wraps_into() {
    let mut system = TextSystem::new();
    let text = "one two three";
    let mut paragraph = system.paragraph(text, STYLE);
    let (wide, _) = system.measure("one two", STYLE, None);
    system.set_width(&mut paragraph, Some(wide + 1.0));
    let caret = |byte: usize| paragraph.caret(text, byte.into());

    assert_eq!(caret(7)[1], 0.0, "after the last letter of the first row");
    assert!((caret(7)[0] - wide).abs() < 0.5);
    assert_eq!(caret(8), [0.0, 20.0, 20.0], "past the blank it broke at");
    let end = paragraph.position_at(text, f32::MAX, 5.0);
    assert_eq!(end, 7.into(), "the blank is after the end of the row");
    assert_eq!(paragraph.position_at(text, -1.0, 25.0), 8.into());
    assert_eq!(
        paragraph.position_at(text, 0.0, 900.0).byte,
        8,
        "the last row"
    );
}

#[test]
fn a_word_broken_in_two_has_a_caret_on_either_row_at_the_break() {
    let mut system = TextSystem::new();
    let text = "wwwwwwww";
    let mut paragraph = system.paragraph(text, STYLE);
    let (half, _) = system.measure("wwww", STYLE, None);
    system.set_width(&mut paragraph, Some(half + 1.0));

    let end = paragraph.position_at(text, f32::MAX, 5.0);
    assert_eq!((end.byte, end.upstream), (4, true));
    let [x, top, _] = paragraph.caret(text, end);
    assert!(
        (x - half).abs() < 0.01 && top == 0.0,
        "{x} on the first row"
    );
    assert_eq!(paragraph.caret(text, 4.into()), [0.0, 20.0, 20.0]);
}

#[test]
fn lines_of_the_text_have_carets_even_when_empty() {
    let mut system = with_every_font();
    for text in ["ab\n\ncd\n", "ab\r\n\r\ncd\r\n", "אב\n\nגד\n"] {
        let paragraph = system.paragraph(text, STYLE);
        let after = text.match_indices('\n').map(|(at, _)| at + 1);
        let starts: Vec<usize> = std::iter::once(0).chain(after).collect();
        assert_eq!(starts.len(), 4, "{text:?}");
        for (row, start) in starts.into_iter().enumerate() {
            let [_, top, height] = paragraph.caret(text, start.into());
            assert_eq!((top, height), (20.0 * row as f32, 20.0), "{text:?}, {row}");
            let found = paragraph.position_at(text, 0.0, top + 10.0);
            let [_, back, _] = paragraph.caret(text, found);
            assert_eq!(back, top, "{text:?}: {found:?} is on the row");
        }
    }
}

#[test]
fn a_highlight_covers_the_bytes_between_two_carets() {
    let mut system = TextSystem::new();
    let text = "hello crab";
    let paragraph = system.paragraph(text, STYLE);
    let [from, to] = [6, 10].map(|byte: usize| paragraph.caret(text, byte.into())[0]);
    let mut rects = Vec::new();

    paragraph.highlight(text, 6..10, |rect| rects.push(rect));
    paragraph.highlight(text, 3..3, |_| panic!("nothing is in it"));

    assert_eq!(rects, [Rect::new(from, 0.0, to - from, 20.0)]);
}

#[test]
fn a_highlight_goes_to_the_edge_on_rows_it_goes_past() {
    let mut system = TextSystem::new();
    let text = "one two three\n\nfour";
    let mut paragraph = system.paragraph(text, STYLE);
    let (wide, _) = system.measure("one two", STYLE, None);
    system.set_width(&mut paragraph, Some(wide + 1.0));
    let mut rects = Vec::new();

    paragraph.highlight(text, 4..17, |rect| rects.push(rect));

    let [from, _, _] = paragraph.caret(text, 4.into());
    let [to, _, _] = paragraph.caret(text, 17.into());
    let edge = wide + 1.0;
    let rows = [
        Rect::new(from, 0.0, edge - from, 20.0),
        Rect::new(0.0, 20.0, edge, 20.0),
        Rect::new(0.0, 40.0, edge, 20.0),
        Rect::new(0.0, 60.0, to, 20.0),
    ];
    assert_eq!(rects, rows);
}

#[test]
fn a_letter_of_several_bytes_has_no_caret_inside() {
    let mut system = with_every_font();
    let text = "ae\u{301}👨‍👩‍👧b";
    let paragraph = system.paragraph(text, STYLE);
    let bounds: Vec<usize> = text.grapheme_indices(true).map(|(at, _)| at).collect();
    let carets: Vec<f32> = bounds
        .iter()
        .map(|at| paragraph.caret(text, (*at).into())[0])
        .collect();
    assert!(
        carets.windows(2).all(|pair| pair[0] < pair[1]),
        "{carets:?}"
    );
    for x in 0..80 {
        let found = paragraph.position_at(text, x as f32, 5.0).byte;
        assert!(bounds.contains(&found) || found == text.len(), "{found}");
    }
}

#[test]
fn a_long_text_edited_is_laid_out_as_if_it_had_been_written_so() {
    let words = [
        "crab", "mangrove", "é", "漢字", "->", " ", "\n", "\n\n", "🦀", "שלום", "(12)", "\r\n",
    ];
    let mut system = with_every_font();
    let mut seed = 11_u32;
    let mut next = |below: usize| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) as usize % below
    };
    let mut kept = 0;
    for round in 0..60 {
        let words = &words[..words.len() - usize::from(round % 10 != 9)];
        let parts = (0..400).map(|_| words[next(9 + 2 * (round % 3 / 2))]);
        let mut text = parts.collect::<Vec<_>>().join([" ", ""][round % 2]);
        let mut edited = system.paragraph(&text, STYLE);
        system.set_width(&mut edited, Some(60.0 + next(400) as f32));
        for step in 0..20 {
            let bounds: Vec<usize> = text.char_indices().map(|(at, _)| at).collect();
            let at = bounds[next(bounds.len())];
            let most = [0, 3, 40, 400][next(4)];
            let to = at + next(1 + most);
            let to = text.ceil_char_boundary(to.min(text.len()));
            let typed = (0..next(4)).map(|_| words[next(words.len())]);
            let mut new = text.clone();
            new.replace_range(at..to, &typed.collect::<String>());

            match system.shape_change(&mut edited, &text, &new) {
                true => kept += 1,
                false => system.set_text(&mut edited, "", &new),
            }
            let mut written = system.paragraph(&new, STYLE);
            system.set_width(&mut written, edited.width);
            let width = Some(60.0 + next(400) as f32);
            let sizes = [&mut edited, &mut written].map(|text| system.size_in(text, width));
            assert_eq!(sizes[0], sizes[1], "round {round}, step {step}");
            let same = edited.lines.unmeasured() == written.lines.unmeasured();
            assert!(same, "round {round}, step {step}");
            text = new;
        }
    }
    assert!(kept > 1_000, "{kept} of 1,200 were changed in place");
}

#[test]
fn an_edit_tells_which_rows_are_others() {
    let mut system = TextSystem::new();
    let mut scene = Scene::new();
    let lines = [
        "The crabs climb the roots when the tide comes in.",
        "",
        "Mud.",
    ];
    let mut text = lines.repeat(20).join("\n");
    let mut paragraph = system.paragraph(&text, STYLE);
    system.set_width(&mut paragraph, Some(150.0));
    let mut rows_of = |system: &mut TextSystem, paragraph: &Paragraph| {
        let mut out = Vec::new();
        system.emit(paragraph, 0..paragraph.rows(), 2.0, &mut scene, &mut out);
        let row = |row: usize| {
            let of_row = out.iter().filter(move |glyph| glyph.row as usize == row);
            of_row.copied().collect::<Vec<_>>()
        };
        (0..paragraph.rows()).map(row).collect::<Vec<_>>()
    };
    assert_eq!(paragraph.take_change(), Change::All);
    let mut before = rows_of(&mut system, &paragraph);

    let mut seed = 9_u32;
    let mut next = |below: usize| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) as usize % below
    };
    let mut told = [0, 0, 0];
    for step in 0..600 {
        let edits = 1 + step % 3 / 2;
        for _ in 0..edits {
            let at = next(text.len());
            let to = (at + next(3)).min(text.len());
            let mut new = text.clone();
            new.replace_range(at..to, ["", "i", "l", "w", "crab", " "][next(6)]);
            system.set_text(&mut paragraph, &text, &new);
            text = new;
        }
        let now = rows_of(&mut system, &paragraph);
        match paragraph.take_change() {
            Change::None => {
                assert_eq!(before, now, "step {step}");
                told[0] += 1;
            }
            Change::Rows(rows) => {
                let others = |(at, pair): (usize, (_, _))| (pair.0 != pair.1).then_some(at);
                let others = before.iter().zip(&now).enumerate().filter_map(others);
                let others: Vec<usize> = others.collect();
                let span = match (others.first(), others.last()) {
                    (Some(first), Some(last)) => last + 1 - first,
                    _ => 0,
                };
                let within = others.iter().all(|row| rows.contains(row));
                let near = rows.len() <= span + 1 || edits > 1;
                assert_eq!(before.len(), now.len());
                assert!(within && near, "step {step}: {rows:?}, {others:?}");
                told[1] += 1;
            }
            Change::All => told[2] += 1,
        }
        before = now;
    }
    assert!(told.iter().all(|times| *times > 20), "{told:?}");
}

#[test]
fn rows_are_told_to_hold_at_the_widths_that_give_the_same_ones() {
    let words = [
        "crab",
        "mangroves",
        "é",
        "漢字",
        "->",
        "well-known",
        " ",
        "\n",
        "🦀",
    ];
    let mut system = with_every_font();
    let mut seed = 5_u32;
    let mut next = |below: usize| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) as usize % below
    };
    let mut seen = [0, 0];
    for round in 0..400 {
        let parts = (0..1 + next(24)).map(|_| words[next(words.len())]);
        let text = parts.collect::<Vec<_>>().join([" ", ""][round % 2]);
        let max_lines = [None, None, Some(2)][round % 3];
        let style = TextStyle { max_lines, ..STYLE };
        let mut broken = |width: f32| {
            let mut paragraph = system.paragraph(&text, style);
            system.set_width(&mut paragraph, Some(width));
            paragraph.lines
        };
        let width = next(2_400) as f32 / 8.0;
        let lines = broken(width);
        let taken = lines.width().ceil();
        if max_lines.is_none() && taken <= width {
            assert!(
                lines.holds_in(taken),
                "{text:?} in {width}, as wide as {taken}"
            );
        }
        for _ in 0..12 {
            let other = next(2_400) as f32 / 8.0;
            let holds = lines.holds_in(other);
            let same = broken(other).same_rows(&lines);
            seen[usize::from(holds)] += 1;
            let every_glyph_fits = width.min(other) > 30.0;
            let exact = every_glyph_fits && max_lines.is_none();
            let told = if exact { holds == same } else { same || !holds };
            assert!(
                told,
                "{text:?} in {width} and in {other}, {max_lines:?}: {same}"
            );
        }
    }
    assert!(seen.iter().all(|times| *times > 500), "{seen:?}");
}

#[test]
fn a_script_first_typed_in_a_long_text_finds_its_font() {
    let mut system = with_every_font();
    let text = "crab ".repeat(200);
    let typed = text.clone() + "漢字";
    let mut edited = system.paragraph(&text, STYLE);
    system.set_text(&mut edited, &text, &typed);
    let written = system.paragraph(&typed, STYLE);
    assert_eq!(edited.extent(), written.extent());
    let lines = &edited.lines;
    assert!(!lines.misses_glyphs());
}

#[test]
fn a_size_in_a_width_is_told_without_moving_the_rows() {
    let mut system = TextSystem::new();
    let text = "one two three four five six seven eight\nnine ten";
    for max_lines in [None, Some(1), Some(3)] {
        let style = TextStyle { max_lines, ..STYLE };
        let mut asked = system.paragraph(text, style);
        system.set_width(&mut asked, Some(120.0));
        asked.take_change();
        let rows = asked.rows();
        for width in [None, Some(60.0), Some(200.0), None, Some(60.0), Some(120.0)] {
            let mut broken = system.paragraph(text, style);
            system.set_width(&mut broken, width);
            let size = system.size_in(&mut asked, width);
            assert_eq!(size, broken.extent(), "{max_lines:?} rows in {width:?}");
        }
        assert_eq!(asked.rows(), rows, "still broken at 120 points");
    }
}

#[test]
fn every_caret_is_found_again_where_it_stands() {
    let mut system = with_every_font();
    let words = [
        "crab",
        "a",
        "mangrove",
        "é",
        "漢字かな",
        "->",
        " ",
        "\n",
        "wwwwwwwwwwww",
    ];
    let mut seed = 7_u32;
    let mut next = |below: usize| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) as usize % below
    };
    for round in 0..300 {
        let parts = (0..1 + next(14)).map(|_| words[next(words.len())]);
        let text = parts.collect::<Vec<_>>().join([" ", ""][next(2)]);
        let align = [Align::Start, Align::Center, Align::End][next(3)];
        let mut paragraph = system.paragraph(&text, TextStyle { align, ..STYLE });
        system.set_width(&mut paragraph, Some(30.0 + next(140) as f32));

        let bounds = text.grapheme_indices(true).map(|(at, _)| at);
        let mut last = [-1.0_f32; 2];
        for byte in bounds.chain([text.len()]) {
            let [x, top, height] = paragraph.caret(&text, byte.into());
            assert!(
                [top, x] >= last,
                "round {round}: {text:?} goes back at {byte}"
            );
            last = [top, x];
            let found = paragraph.position_at(&text, x, top + height / 2.0);
            let again = paragraph.caret(&text, found);
            assert!(
                again[1] == top && (again[0] - x).abs() < 0.01,
                "round {round}: {text:?}, {byte} is found at {found:?}"
            );
        }
    }
}

#[test]
fn a_word_is_shaped_once_for_every_size() {
    let mut system = TextSystem::new();
    system.paragraph("crab crab", STYLE);
    let known = system.words.len();

    system.paragraph("crab", TextStyle::new(12.0, Rgba::BLACK));

    assert_eq!(known, 2, "the word and the space");
    assert_eq!(system.words.len(), known, "no new entry");
}

#[test]
fn the_word_cache_keeps_two_generations_at_most() {
    let mut system = TextSystem::new();
    for word in 0..5_000 {
        system.paragraph(&format!("w{word}"), STYLE);
    }
    assert!(
        system.words.len() <= 2 * 2048,
        "{} words",
        system.words.len()
    );
    assert!(system.words.len() > 2048, "the younger generation is full");
}

#[test]
fn punctuation_marks_stay_in_one_word() {
    let mut system = TextSystem::new();
    let arrow = system.paragraph("a->b", STYLE);
    let (width, height) = arrow.extent();
    let mut narrow = system.paragraph("a->b", STYLE);

    system.set_width(&mut narrow, Some(width * 0.6));

    assert!(narrow.extent().1 > height, "wrapped");
    let lines = &narrow.lines;
    assert!(
        lines.row_lengths().all(|glyphs| glyphs != 1),
        "no line holds `-` or `>` alone"
    );
}

#[test]
fn a_width_the_lines_fit_in_keeps_the_unwrapped_layout() {
    let mut system = TextSystem::new();
    let mut scene = Scene::new();
    let mut paragraph = system.paragraph("one two", STYLE);
    let (unwrapped, height) = paragraph.extent();
    let before = emitted(&mut system, &paragraph, &mut scene);

    system.set_width(&mut paragraph, Some(unwrapped.ceil()));

    let lines = &paragraph.lines;
    assert!(lines.holds_in(unwrapped.ceil()), "not broken again");
    assert_eq!(paragraph.extent(), (unwrapped, height));
    assert_eq!(emitted(&mut system, &paragraph, &mut scene), before);
}

#[test]
fn widening_a_wrapped_paragraph_restores_its_lines() {
    let mut system = TextSystem::new();
    let mut paragraph = system.paragraph("one two three", STYLE);
    let (unwrapped, height) = paragraph.extent();

    system.set_width(&mut paragraph, Some(unwrapped / 2.0));
    assert!(paragraph.extent().1 > height, "wrapped");
    system.set_width(&mut paragraph, Some(unwrapped + 10.0));

    assert_eq!(paragraph.extent(), (unwrapped, height));
}

#[test]
fn new_text_wraps_at_the_width_already_set() {
    let mut system = TextSystem::new();
    let mut paragraph = system.paragraph("one two", STYLE);
    let (pair, height) = paragraph.extent();
    system.set_width(&mut paragraph, Some(pair.ceil()));

    system.set_text(&mut paragraph, "", "one two one two");

    let (width, wrapped) = paragraph.extent();
    assert!(width <= pair.ceil(), "{width} fits in {pair}");
    assert!(wrapped > height, "{wrapped} is more than one line");
}

#[test]
fn a_reset_paragraph_has_the_metrics_of_a_new_one() {
    let mut system = TextSystem::new();
    let mut paragraph = system.paragraph("small\nold label", STYLE);
    system.set_width(&mut paragraph, Some(12.0));
    let style = TextStyle::new(24.0, Rgba::rgb(255, 0, 0));
    system.reset(&mut paragraph, "New label", style);
    let mut fresh = system.paragraph("New label", style);
    assert_eq!(paragraph.color(), style.color);
    assert_eq!(paragraph.extent(), fresh.extent());
    system.set_width(&mut paragraph, Some(12.0));
    system.set_width(&mut fresh, Some(12.0));
    assert_eq!(paragraph.extent(), fresh.extent());
}

#[test]
fn an_empty_replacement_has_no_old_glyphs() {
    let mut system = TextSystem::new();
    let mut paragraph = system.paragraph("old", STYLE);
    system.reset(&mut paragraph, "", STYLE);
    assert_eq!(inks(&mut system, &paragraph, &mut Scene::new()), []);
    assert_eq!(paragraph.extent(), system.paragraph("", STYLE).extent());
}

#[test]
fn longer_text_measures_wider_and_one_line_is_one_line_height() {
    let mut system = TextSystem::new();

    let (short, height) = system.measure("Hi", STYLE, None);
    let (long, _) = system.measure("Hi there, crab", STYLE, None);

    assert!(short > 0.0 && long > short, "{short} then {long}");
    assert_eq!(height, 20.0);
}

#[test]
fn text_wraps_at_the_given_width() {
    let mut system = TextSystem::new();
    let (full, _) = system.measure("one two three four", STYLE, None);

    let (width, height) = system.measure("one two three four", STYLE, Some(full / 2.0));

    assert!(width <= full / 2.0, "{width} of {full}");
    assert!(height >= 40.0, "at least two lines, got {height}");
}

#[test]
fn each_visible_character_becomes_one_glyph_left_to_right() {
    let mut system = TextSystem::new();
    let mut scene = Scene::new();

    let placed = glyphs(&mut system, &mut scene, "a b c");

    assert_eq!(placed.len(), 3, "spaces draw nothing");
    assert!(placed[0].0.x < placed[1].0.x && placed[1].0.x < placed[2].0.x);
    for (rect, _) in &placed {
        assert!(rect.w > 0.0 && rect.h > 0.0);
        assert!(
            rect.y >= 0.0 && rect.y + rect.h <= 20.0,
            "inside the line: {rect:?}"
        );
    }
    assert!(scene.atlas.is_dirty());
}

#[test]
fn a_repeated_glyph_is_rasterized_once() {
    let mut system = TextSystem::new();
    let mut scene = Scene::new();

    let placed = glyphs(&mut system, &mut scene, "aa");
    scene.atlas.take_dirty();
    let again = glyphs(&mut system, &mut scene, "a");

    assert_eq!(placed[0].1.atlas, placed[1].1.atlas);
    assert_eq!(again[0].1.atlas, placed[0].1.atlas);
    assert!(!scene.atlas.is_dirty(), "nothing new to rasterize");
}

#[test]
fn a_paragraph_is_measured_and_rewritten_without_starting_over() {
    let mut system = TextSystem::new();
    let mut scene = Scene::new();
    let mut paragraph = system.paragraph("12", STYLE);
    let (two_digits, _) = paragraph.extent();

    system.set_text(&mut paragraph, "", "123");
    let (three_digits, height) = paragraph.extent();
    let inks = inks(&mut system, &paragraph, &mut scene);

    assert!(three_digits > two_digits);
    assert_eq!(height, 20.0);
    assert_eq!(inks.len(), 3);
}

#[test]
#[cfg(target_os = "macos")]
fn text_the_interface_font_does_not_cover_brings_in_the_fonts_that_do() {
    let mut system = with_every_font();
    let mut scene = Scene::new();

    let latin = glyphs(&mut system, &mut scene, "Aratu");
    assert_eq!(latin.len(), 5);
    assert_eq!(system.styles[0].cuts.len(), 1, "the interface font alone");

    let kanji = glyphs(&mut system, &mut scene, "日本");
    assert_eq!(kanji.len(), 2, "drawn with a font that has them");
    assert_eq!(system.styles[0].cuts.len(), 2, "and only that one");
}

#[test]
#[ignore = "prints timings: cargo test --release -p aratu-text time_ -- --ignored --nocapture"]
fn time_the_first_label() {
    use std::time::Instant;

    let start = Instant::now();
    let mut system = TextSystem::new();
    let fonts = start.elapsed();
    let mut scene = Scene::new();
    let shaping = Instant::now();
    let mut paragraph = system.paragraph("Aratu 0 of 180 lit", STYLE);
    let shaped = shaping.elapsed();
    let emitting = Instant::now();
    let mut out = Vec::new();
    system.emit(&paragraph, 0..paragraph.rows(), 2.0, &mut scene, &mut out);
    let emitted = emitting.elapsed();
    let again = Instant::now();
    system.set_text(&mut paragraph, "", "Aratu 1 of 180 lit");
    system.emit(&paragraph, 0..paragraph.rows(), 2.0, &mut scene, &mut out);
    println!(
        "fonts {fonts:?}, first shape {shaped:?}, first emit {emitted:?}, next label {:?}",
        again.elapsed()
    );
}

#[test]
fn a_denser_display_gets_more_texels_for_the_same_logical_size() {
    let mut system = TextSystem::new();
    let mut scene = Scene::new();
    let mut at = |scale: f32| {
        let paragraph = system.paragraph("M", STYLE);
        let (rect, ink) = inks_at(scale, &mut system, &paragraph, &mut scene)[0];
        (rect, mask(ink))
    };

    let (rect_1x, glyph_1x) = at(1.0);
    let (rect_2x, glyph_2x) = at(2.0);

    assert!(glyph_2x.atlas[2] > glyph_1x.atlas[2], "more texels across");
    assert!((rect_2x.w - rect_1x.w).abs() <= 1.0, "about the same width");
}

#[cfg(target_vendor = "apple")]
#[test]
fn an_emoji_is_a_picture_in_its_own_colors() {
    let mut system = with_pictures().with_platform(Platform {
        installed: Some(aratu_fonts::installed),
        emoji: Some(|size| [size + 4.0, 4.0]),
        ..Platform::default()
    });
    let mut scene = Scene::new();
    let paragraph = system.paragraph("a🎉🎉", STYLE);
    let inks = inks(&mut system, &paragraph, &mut scene);

    assert_eq!(inks.len(), 3);
    assert!(matches!(inks[0].1, Ink::Mask(_)));
    let (rect, Ink::Color(party)) = inks[1] else {
        panic!("a color glyph")
    };
    assert_eq!(inks[2].1, inks[1].1, "one image for both");
    assert_eq!(scene.images.len(), 1);
    let (_, image) = scene.images.slot(party.image).expect("the emoji's image");
    assert_eq!([image.width(), image.height()], [40, 40], "20 points at 2x");
    assert_eq!(
        [rect.w, rect.h],
        [20.0, 20.0],
        "larger than the text, of 16"
    );
    assert!(
        image
            .pixels()
            .chunks_exact(4)
            .all(|texel| texel[..3].iter().all(|channel| *channel <= texel[3])),
        "premultiplied"
    );
    assert!(image.pixels().chunks_exact(4).any(|texel| texel[3] == 255));
}

fn locating(locate: aratu_fonts::Locate) -> TextSystem {
    TextSystem::new().with_platform(Platform {
        locate: Some(locate),
        ..Platform::default()
    })
}

#[cfg(target_os = "macos")]
fn in_file(file: &str, name: &str) -> Vec<Source> {
    vec![Source {
        which: Which::Name(name.into()),
        ..Source::from(PathBuf::from(file))
    }]
}

#[cfg(target_os = "macos")]
#[test]
fn the_font_a_platform_names_is_the_instance_of_that_name() {
    fn hebrew(_: &str, weight: u16, _: bool, _: Option<f32>) -> Vec<Source> {
        let name = if weight > 400 {
            ".SFHebrew-Bold"
        } else {
            ".SFHebrew-Regular"
        };
        in_file("/System/Library/Fonts/SFHebrew.ttf", name)
    }
    let mut system = locating(hebrew);
    let mut width = |weight| {
        let paragraph = system.paragraph("שלום", sized(16.0, weight));
        let cut = system.styles.last().expect("a style").cuts[1];
        let coords = system.fonts.cut(cut).font.normalized_coords().to_vec();
        (paragraph.extent().0, coords)
    };
    let (regular, plain) = width(Weight::REGULAR);
    let (bold, heavy) = width(Weight::BOLD);
    assert!(bold > regular, "{bold} and {regular}");
    assert_ne!(plain, heavy);
}

#[cfg(target_os = "macos")]
#[test]
fn a_font_found_for_a_style_serves_the_ones_that_ask_the_same() {
    static ASKED: AtomicUsize = AtomicUsize::new(0);
    fn hebrew(_: &str, _: u16, _: bool, _: Option<f32>) -> Vec<Source> {
        ASKED.fetch_add(1, Ordering::SeqCst);
        in_file("/System/Library/Fonts/SFHebrew.ttf", ".SFHebrew-Regular")
    }
    let mut system = locating(hebrew);
    for letter_spacing in [0.0, 1.0, 2.0] {
        for size in [9.0, 12.0, 17.0] {
            let style = TextStyle::new(size, Rgba::BLACK);
            let style = TextStyle {
                letter_spacing,
                ..style
            };
            system.paragraph("שלום", style);
        }
    }
    assert_eq!(ASKED.load(Ordering::SeqCst), 1);
}

#[test]
fn a_letter_no_font_has_is_looked_for_once() {
    static ASKED: AtomicUsize = AtomicUsize::new(0);
    fn nothing(_: &str, _: u16, _: bool, _: Option<f32>) -> Vec<Source> {
        ASKED.fetch_add(1, Ordering::SeqCst);
        Vec::new()
    }
    let mut system = locating(nothing);
    for text in ["\u{10ffff}", "a \u{10ffff}", "\u{10ffff}\u{10ffff}"] {
        let paragraph = system.paragraph(text, STYLE);
        assert!(!paragraph.lines.misses_glyphs());
        assert!(paragraph.extent().0 > 0.0, "a box stands for it");
    }
    assert_eq!(ASKED.load(Ordering::SeqCst), 1);
}

#[cfg(target_os = "macos")]
#[test]
fn a_letter_that_asks_for_color_has_it() {
    let mut system = with_pictures();
    let mut scene = Scene::new();
    let mut is_in_color = |text: &str| {
        let paragraph = system.paragraph(text, STYLE);
        let inks = inks(&mut system, &paragraph, &mut scene);
        assert_eq!(inks.len(), 1, "{text}");
        matches!(inks[0].1, Ink::Color(_))
    };
    for text in ["❤\u{fe0f}", "1\u{fe0f}\u{20e3}", "🎉"] {
        assert!(is_in_color(text), "{text}");
    }
    assert!(!is_in_color("1"));
}

#[cfg(target_os = "macos")]
#[test]
fn the_platform_tells_an_outline_its_font_does_not() {
    const CHINESE: &str = "/System/Library/PrivateFrameworks/FontServices.framework/Resources\
        /Reserved/PingFangUI.ttc";
    if !PathBuf::from(CHINESE).exists() {
        return;
    }
    fn chinese(_: &str, _: u16, _: bool, _: Option<f32>) -> Vec<Source> {
        in_file(CHINESE, ".PingFangUITextTC-Semibold")
    }
    fn square(source: &Source, glyph: u16, each: &mut dyn FnMut(Step)) -> bool {
        assert_eq!(
            source.which,
            Which::Name(".PingFangUITextTC-Semibold".into())
        );
        assert_ne!(glyph, 0);
        each(Step::Move([0.0, 0.0]));
        for corner in [[1.0, 0.0], [1.0, 0.5], [0.0, 0.5]] {
            each(Step::Line(corner));
        }
        each(Step::Close);
        true
    }
    let mut system = TextSystem::new().with_platform(Platform {
        locate: Some(chinese),
        outline: Some(square),
        ..Platform::default()
    });
    let mut scene = Scene::new();
    let drawn = glyphs(&mut system, &mut scene, "漢字");
    assert_eq!(drawn.len(), 2);
    let [_, _, width, height] = drawn[0].1.atlas;
    assert_eq!((width, height), (32, 16), "16 points at 2x");
}

#[cfg(target_os = "macos")]
#[test]
fn the_platform_draws_a_color_glyph_whose_picture_is_not_read() {
    fn draw(source: &Source, glyph: u16, size: f32) -> Option<(Image, [i32; 2])> {
        assert!(source.file.ends_with("Apple Color Emoji.ttc"), "{source:?}");
        assert_eq!(size, 32.0);
        assert_ne!(glyph, 0);
        Some((Image::new(4, 2, vec![255; 32])?, [-1, 3]))
    }
    let mut system = TextSystem::new().with_platform(Platform {
        installed: Some(aratu_fonts::installed),
        paint: Some(draw),
        ..Platform::default()
    });
    let mut scene = Scene::new();
    let paragraph = system.paragraph("a🎉", STYLE);
    let inks = inks(&mut system, &paragraph, &mut scene);
    assert!(matches!(inks[0].1, Ink::Mask(_)));
    assert!(matches!(inks[1].1, Ink::Color(_)));
    assert_eq!([inks[1].0.w, inks[1].0.h], [2.0, 1.0]);
    assert_eq!(scene.images.len(), 1);
}

/// How far across each letter of a text is, by where a caret before it and one after it are.
fn letters(paragraph: &Paragraph, text: &str) -> Vec<(String, [f32; 2])> {
    let letter = |(at, letter): (usize, &str)| {
        let before = paragraph.caret(text, at.into())[0];
        let end = Position {
            byte: at + letter.len(),
            upstream: true,
        };
        let after = paragraph.caret(text, end)[0];
        (letter.to_owned(), [before.min(after), before.max(after)])
    };
    text.grapheme_indices(true).map(letter).collect()
}

/// The letters of a text from the left to the right of the row they are on.
fn seen(paragraph: &Paragraph, text: &str) -> String {
    let mut letters = letters(paragraph, text);
    letters.sort_by(|(_, one), (_, other)| one[0].total_cmp(&other[0]));
    letters.into_iter().map(|(letter, _)| letter).collect()
}

#[test]
fn text_that_runs_right_to_left_is_seen_from_the_right() {
    let mut system = with_every_font();
    for (text, shown) in [
        ("שלום עולם", "םלוע םולש"),
        ("abc שלום xyz", "abc םולש xyz"),
        ("שלום abc עולם", "םלוע abc םולש"),
        ("עולה 120 שקל", "לקש 120 הלוע"),
        ("a (שלום) b", "a (םולש) b"),
        ("abc", "abc"),
    ] {
        let paragraph = system.paragraph(text, STYLE);
        assert_eq!(seen(&paragraph, text), shown);
        let whole: f32 = (letters(&paragraph, text).iter())
            .map(|(_, [from, to])| to - from)
            .sum();
        let (width, _) = paragraph.extent();
        assert!((whole - width).abs() < 0.05, "{text}: {whole} of {width}");
    }
}

#[test]
fn glyphs_are_drawn_where_their_carets_are() {
    let mut system = with_every_font();
    let text = "abc שלום 12";
    let paragraph = system.paragraph(text, STYLE);
    let drawn = glyphs(&mut system, &mut Scene::new(), text);
    let letters = letters(&paragraph, text);
    let shown: Vec<_> = (letters.iter())
        .filter(|(letter, _)| letter != " ")
        .collect();
    assert_eq!(drawn.len(), shown.len());
    for (letter, [from, to]) in shown {
        let within = |(rect, _): &&(Rect, GlyphStyle)| {
            let middle = rect.x + rect.w / 2.0;
            *from < middle && middle < *to
        };
        assert_eq!(drawn.iter().filter(within).count(), 1, "{letter}");
    }
}

#[test]
fn a_line_starts_where_its_first_letter_runs_from() {
    let mut system = with_every_font();
    let text = "שלום עולם\nabc";
    for (align, hebrew, latin) in [
        (Align::Start, 1.0, 0.0),
        (Align::Center, 0.5, 0.5),
        (Align::End, 0.0, 1.0),
    ] {
        let mut paragraph = system.paragraph(text, TextStyle { align, ..STYLE });
        system.set_width(&mut paragraph, Some(200.0));
        assert_eq!(paragraph.placed_across(), Some(200.0));
        for (line, room) in [("שלום עולם", hebrew), ("abc", latin)] {
            let from = text.find(line).expect("a line of it");
            let width = system.measure(line, STYLE, None).0;
            let letters = letters(&paragraph, text);
            let count = text[..from].graphemes(true).count();
            let letters = &letters[count..][..line.graphemes(true).count()];
            let left = letters.iter().map(|(_, [from, _])| *from);
            let left = left.fold(f32::INFINITY, f32::min);
            let wanted = (200.0 - width) * room;
            assert!((left - wanted).abs() < 0.05, "{line} {align:?}: {left}");
        }
    }
}

#[test]
fn brackets_stay_with_what_they_hold_whichever_way_it_runs() {
    let mut system = with_every_font();
    for text in ["(שלום)", "abcשלום", "שלום,"] {
        let mut paragraph = system.paragraph(text, STYLE);
        let (width, height) = paragraph.extent();
        assert_eq!(paragraph.min_width(), width, "{text} is one word");
        system.set_width(&mut paragraph, Some(width));
        assert_eq!(paragraph.extent().1, height);
    }
}

#[test]
fn every_caret_of_a_text_that_runs_both_ways_is_found_again() {
    let mut system = with_every_font();
    let words = [
        "crab", "שלום", "عربي", "12", "(", ")", " ", " ", "\n", "漢字", "a-ב", "\t",
    ];
    let mut seed = 3_u32;
    let mut next = |below: usize| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) as usize % below
    };
    for round in 0..400 {
        let parts = (0..1 + next(12)).map(|_| words[next(words.len())]);
        let text = parts.collect::<Vec<_>>().join([" ", ""][next(2)]);
        let align = [Align::Start, Align::Center, Align::End][next(3)];
        let mut paragraph = system.paragraph(&text, TextStyle { align, ..STYLE });
        system.set_width(&mut paragraph, Some(60.0 + next(140) as f32));

        let bounds = text.grapheme_indices(true).map(|(at, _)| at);
        for byte in bounds.chain([text.len()]) {
            for upstream in [false, true] {
                let [x, top, height] = paragraph.caret(&text, Position { byte, upstream });
                let found = paragraph.position_at(&text, x, top + height / 2.0);
                let again = paragraph.caret(&text, found);
                assert!(
                    again[1] == top && (again[0] - x).abs() < 0.02,
                    "round {round}: {text:?}, {byte} at {x} is found at {found:?}, {}",
                    again[0]
                );
            }
        }
    }
}

#[test]
fn a_highlight_of_text_that_runs_both_ways_covers_each_part_of_it() {
    let mut system = with_every_font();
    let text = "abc שלום xyz";
    let paragraph = system.paragraph(text, STYLE);
    let taken = |range: Range<usize>| {
        let mut rects = Vec::new();
        paragraph.highlight(text, range, |rect| rects.push(rect));
        rects
    };
    let letters = letters(&paragraph, text);
    let width = |range: Range<usize>| -> f32 {
        letters[range].iter().map(|(_, [from, to])| to - from).sum()
    };
    let whole = taken(0..text.len());
    assert_eq!(whole.len(), 1, "{whole:?}");
    assert!((whole[0].w - paragraph.extent().0).abs() < 0.05);

    let apart = taken(2..6);
    assert_eq!(
        apart.len(),
        2,
        "the end of one part and the start of the other"
    );
    let taken: f32 = apart.iter().map(|rect| rect.w).sum();
    assert!((taken - width(2..5)).abs() < 0.05);
}

#[test]
fn an_ellipsis_ends_a_line_where_its_text_does() {
    let mut system = with_every_font();
    let style = TextStyle {
        max_lines: Some(1),
        ..STYLE
    };
    for (text, ends_left) in [("one two three four", false), ("אחת שתיים שלוש ארבע", true)]
    {
        let mut paragraph = system.paragraph(text, style);
        system.set_width(&mut paragraph, Some(70.0));
        assert!(paragraph.lines.ellipsized());
        let mut scene = Scene::new();
        let drawn = emitted(&mut system, &paragraph, &mut scene);
        let at = |rect: &Rect| rect.x + rect.w / 2.0;
        let middle = drawn.iter().map(|(rect, _)| at(rect)).sum::<f32>() / drawn.len() as f32;
        let mut flat = drawn.iter().filter(|(rect, _)| rect.w > 3.0 * rect.h);
        let (dots, _) = flat.next().expect("the dots");
        assert_eq!(at(dots) < middle, ends_left, "{text}");
    }
}

#[test]
fn a_tab_goes_to_the_next_stop() {
    let mut system = TextSystem::new();
    let stop = 8.0 * system.measure(" ", STYLE, None).0;
    let mut after = |text: &str| {
        let paragraph = system.paragraph(text, STYLE);
        let byte = text.rfind('\t').expect("a tab") + 1;
        paragraph.caret(text, byte.into())[0]
    };
    assert!((after("\tb") - stop).abs() < 0.01);
    assert!((after("a\tb") - stop).abs() < 0.01);
    assert!((after("a\t\tb") - 2.0 * stop).abs() < 0.01);
    assert!((after("wide enough\tb") / stop).fract() < 0.01);
}

#[test]
fn a_word_is_shaped_for_the_way_it_runs() {
    let mut system = with_every_font();
    system.paragraph("(a", STYLE);
    let known = system.words.len();
    system.paragraph("שלום (", STYLE);
    let alone = system.paragraph("(", STYLE);
    let turned = system.paragraph("ש(", STYLE);
    assert!(system.words.len() > known);
    assert!(alone.extent().0 > 0.0 && turned.extent().0 > alone.extent().0);
}

/// A family of the Mac's, as an app would bring one, with some of its files.
#[cfg(target_os = "macos")]
fn georgia_in<const FILES: usize>(kinds: [&str; FILES]) -> &'static FontFamily {
    let files = kinds.map(|kind| {
        let file = format!("/System/Library/Fonts/Supplemental/Georgia{kind}.ttf");
        let bytes = std::fs::read(file).expect("a font of macOS");
        &*Box::leak(bytes.into_boxed_slice())
    });
    Box::leak(Box::new(FontFamily::new(Box::leak(Box::new(files)))))
}

#[cfg(target_os = "macos")]
fn georgia() -> &'static FontFamily {
    georgia_in(["", " Bold", " Italic", " Bold Italic"])
}

#[test]
#[cfg(target_os = "macos")]
fn a_text_is_set_in_the_family_it_asks_for() {
    let mut system = with_every_font();
    let family = georgia();
    let mut width = |family, weight, italic| {
        let style = TextStyle {
            family,
            weight,
            italic,
            ..STYLE
        };
        system.measure("Low tide", style, None).0
    };
    let interface = width(None, Weight::REGULAR, false);
    let kinds = [
        (Weight::REGULAR, false),
        (Weight::BOLD, false),
        (Weight::REGULAR, true),
        (Weight::BOLD, true),
    ];
    let widths = kinds.map(|(weight, italic)| width(Some(family), weight, italic));
    for (at, one) in widths.iter().enumerate() {
        let others = widths[at + 1..].iter().chain([&interface]);
        assert!(others.into_iter().all(|other| other != one), "{widths:?}");
    }
    let nearest = width(Some(family), Weight::SEMIBOLD, false);
    assert_eq!(nearest, widths[1], "the nearest weight there is");
    assert_eq!(width(None, Weight::REGULAR, false), interface);
}

#[test]
#[cfg(target_os = "macos")]
fn a_font_with_no_bold_has_its_lines_thickened_for_one() {
    let mut system = with_every_font();
    let mut scene = Scene::new();
    let mut drawn = |family, weight| {
        let style = TextStyle {
            family: Some(family),
            ..sized(100.0, weight)
        };
        let paragraph = system.paragraph("l", style);
        let glyphs = emitted(&mut system, &paragraph, &mut scene);
        (paragraph.extent().0, glyphs[0].0, glyphs[0].1.atlas)
    };
    let alone = georgia_in([""]);
    let regular = drawn(alone, Weight::REGULAR);
    let (advance, thin, _) = regular;
    let (bold_advance, thick, _) = drawn(alone, Weight::BOLD);
    assert_eq!(bold_advance, advance, "it takes as much room");
    let [wider, taller] = [thick.w - thin.w, thick.h - thin.h];
    let more = 100.0 / 34.0;
    assert!((wider - more).abs() <= 0.5 && (taller - more).abs() <= 0.5);
    assert_eq!(thick.x, thin.x);
    assert!((thick.y + thick.h - thin.y - thin.h).abs() <= 0.5);

    assert_eq!(drawn(alone, Weight::MEDIUM), regular);
    let whole = georgia();
    let its_own = drawn(whole, Weight::BOLD);
    assert_eq!(drawn(whole, Weight::BLACK), its_own);
}

#[test]
#[cfg(target_os = "macos")]
fn what_a_family_lacks_is_set_in_the_fonts_of_the_system() {
    let mut system = with_every_font();
    let style = TextStyle {
        family: Some(georgia()),
        ..STYLE
    };
    let alone = system.measure("潮", STYLE, None).0;
    let words = system.measure("Tide ", style, None).0;
    let both = system.measure("Tide 潮", style, None).0;
    assert!(alone > 10.0 && (both - words - alone).abs() < 0.01);

    let mut scene = Scene::new();
    let paragraph = system.paragraph("Tide 潮", style);
    assert_eq!(inks(&mut system, &paragraph, &mut scene).len(), 5);
}

#[test]
#[cfg(target_os = "macos")]
fn a_system_with_a_family_sets_every_text_in_it() {
    let family = Some(georgia());
    let style = TextStyle { family, ..STYLE };
    let asked = with_every_font().measure("Low tide", style, None);
    let mut system = with_every_font().with_family(family);
    assert_eq!(system.measure("Low tide", STYLE, None), asked);
}

/// Menlo for texts of code, in one of its two weights; nothing for others.
#[cfg(target_os = "macos")]
fn menlo(design: Design, weight: u16, _: bool, size: Option<f32>) -> Option<Source> {
    let name = if weight > 400 {
        "Menlo-Bold"
    } else {
        "Menlo-Regular"
    };
    assert!(matches!(size, Some(12.0 | 16.0)), "{size:?}");
    (design == Design::Monospaced).then(|| Source {
        which: Which::Name(name.into()),
        ..Source::from(PathBuf::from("/System/Library/Fonts/Menlo.ttc"))
    })
}

#[test]
#[cfg(target_os = "macos")]
fn a_font_of_the_system_is_asked_for_by_its_design() {
    let mut system = TextSystem::new().with_platform(Platform {
        designed: Some(menlo),
        ..Platform::default()
    });
    let mut width = |family, text: &str, size, weight| {
        let style = TextStyle {
            family,
            ..sized(size, weight)
        };
        system.measure(text, style, None).0
    };
    let code = Some(&FontFamily::MONOSPACED);
    for size in [12.0, 16.0] {
        for weight in [Weight::REGULAR, Weight::BOLD] {
            let [narrow, wide] = ["iiii", "WWWW"].map(|text| width(code, text, size, weight));
            assert_eq!(narrow, wide, "every letter of Menlo is as wide as others");
        }
    }
    let serif = Some(&FontFamily::SERIF);
    let [asked, interface] = [serif, None].map(|family| width(family, "Tide", 16.0, Weight::BOLD));
    assert_eq!(asked, interface, "where there is none");
}

/// The left half of its box and a line across the middle, a tenth of the box wide.
const HALF: Icon = Icon::new(
    "<svg viewBox='0 0 20 20'><path d='M0 0h10v20H0z'/><path d='M0 10h20' stroke='red'
     stroke-width='2'/></svg>",
);

fn icon(system: &mut TextSystem, icon: Icon, size: f32) -> Paragraph {
    let style = TextStyle { size, ..STYLE };
    let mut paragraph = Paragraph::new(style);
    system.set_icon(&mut paragraph, icon, style);
    paragraph
}

#[test]
fn an_icon_is_a_glyph_as_large_as_its_text() {
    let mut system = TextSystem::new();
    let mut scene = Scene::new();
    let mut half = icon(&mut system, HALF, 20.0);
    assert_eq!(half.extent(), (20.0, 20.0));
    assert_eq!((half.min_width(), half.rows()), (20.0, 1));
    assert_eq!(system.baseline_in(&mut half, None), 20.0);

    let [(rect, style)] = emitted(&mut system, &half, &mut scene)[..] else {
        panic!("one glyph");
    };
    assert_eq!(rect, Rect::new(0.0, 0.0, 20.0, 20.0));
    let [x, y, width, _] = style.atlas.map(usize::from);
    let across = scene.atlas.size().0 as usize;
    let texel = |right: usize, down: usize| scene.atlas.pixels()[(y + down) * across + x + right];
    assert_eq!(width, 40);
    assert_eq!([texel(19, 0), texel(20, 0)], [255, 0], "the half");
    assert_eq!(
        [17, 18, 21, 22].map(|down| texel(39, down)),
        [0, 255, 255, 0]
    );

    let again = emitted(&mut system, &half, &mut scene);
    assert_eq!(again[0].1.atlas, style.atlas, "it is drawn once");
    let larger = icon(&mut system, HALF, 24.0);
    assert_ne!(
        emitted(&mut system, &larger, &mut scene)[0].1.atlas,
        style.atlas
    );
}

#[test]
fn a_paragraph_keeps_its_icon_in_another_style_until_it_has_a_text() {
    let mut system = TextSystem::new();
    let mut paragraph = icon(&mut system, HALF, 20.0);
    let larger = TextStyle {
        size: 30.0,
        ..STYLE
    };
    system.restyle(&mut paragraph, "", larger);
    assert_eq!(
        (paragraph.icon(), paragraph.extent()),
        (Some(HALF), (30.0, 30.0))
    );

    system.reset(&mut paragraph, "words", STYLE);
    assert_eq!(paragraph.icon(), None);
    assert_eq!(paragraph.extent(), system.measure("words", STYLE, None));
    system.restyle(&mut paragraph, "words", larger);
    assert_eq!(paragraph.extent(), system.measure("words", larger, None));
}

#[test]
fn an_icon_that_is_no_svg_shows_nothing() {
    let mut system = TextSystem::new();
    let none = icon(&mut system, Icon::new("a word"), 20.0);
    assert_eq!(none.extent(), (20.0, 20.0));
    assert!(emitted(&mut system, &none, &mut Scene::new()).is_empty());
}
