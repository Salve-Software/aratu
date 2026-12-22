//! Weight, spacing, figures and alignment.

use aratu_scene::{Rgba, Scene};

use super::{STYLE, emitted, first_glyph_x};
use crate::{Align, TextStyle, TextSystem, Weight};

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
