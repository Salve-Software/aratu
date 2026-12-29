use aratu_fonts::{Platform, Weights};
use aratu_scene::{Rgba, Scene};

use super::{STYLE, emitted, first_glyph_x, with_every_font};
use crate::{Align, Span, TextStyle, TextSystem, Weight};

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
fn what_the_user_adds_makes_each_weight_of_a_text_heavier() {
    let mut system = with_every_font();
    let mut width = |added, [first, second]: [Weight; 2]| {
        system.set_added_weight(added);
        let style = TextStyle {
            weight: first,
            ..STYLE
        };
        let own = Span {
            weight: Some(second),
            ..Span::default()
        };
        let mut paragraph = system.paragraph("", style);
        let spans = vec![(5, Span::default()), (11, own)];
        system.set_spans(&mut paragraph, "Hello crab!", spans, style);
        paragraph.extent().0
    };
    let written = [Weight::REGULAR, Weight::SEMIBOLD];
    let plain = width(0, written);
    let bold = width(300, written);
    assert!(bold > plain, "{bold} and {plain}");
    assert_eq!(bold, width(0, [Weight::BOLD, Weight::BLACK]));
    assert_eq!(width(0, written), plain, "as it was");
    assert_eq!(width(5_000, written), width(0, [Weight(1_000); 2]));
}

#[test]
fn a_platform_says_how_a_text_gets_heavier() {
    let mut system = with_every_font().with_platform(Platform {
        weights: Some(&Weights {
            axis: |weight| f32::from(weight),
            heavier: |weight, added| if added > 0 { weight + 100 } else { weight },
        }),
        ..with_every_font().typesetter.get_mut().fonts.platform
    });
    system.set_added_weight(300);
    let light = TextStyle {
        weight: Weight::LIGHT,
        ..STYLE
    };
    let shown = system.measure("Hello crab", light, None);
    assert_eq!(shown, with_every_font().measure("Hello crab", STYLE, None));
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
    let known = system.typesetter.get_mut().words.len();

    system.paragraph(
        "crab",
        TextStyle {
            weight: Weight::BOLD,
            ..STYLE
        },
    );

    assert_eq!(system.typesetter.get_mut().words.len(), known + 1);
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
fn a_style_comes_out_the_same_after_many_others_and_at_another_scale() {
    let rows = |system: &mut TextSystem, at: u8| {
        let size = 10.0 + f32::from(at / 2);
        let style = TextStyle {
            weight: [Weight::REGULAR, Weight::BOLD][usize::from(at % 2)],
            line_height: at.is_multiple_of(3).then_some(20.3 + size),
            letter_spacing: f32::from(at % 4),
            ..TextStyle::new(size, Rgba::BLACK)
        };
        let paragraph = system.paragraph("Low tide", style);
        (paragraph.extent(), paragraph.baseline())
    };
    let whole = Platform {
        has_whole_pixel_rows: true,
        ..with_every_font().typesetter.get_mut().fonts.platform
    };
    let mut system = with_every_font().with_platform(whole);
    for scale in [1.0, 2.625] {
        system.set_scale(scale);
        for at in (0..20).chain((0..20).rev()) {
            let mut own = with_every_font().with_platform(whole);
            own.set_scale(scale);
            assert_eq!(rows(&mut system, at), rows(&mut own, at), "{at}");
        }
    }
}
