use aratu_components::{avatar, list_row, theme};
use aratu_ui::images::{Format, blank, encode};
use aratu_ui::{
    Appearance, Element, Headless, Image, ImageSource, Insets, Rgba, column, row, safe_area, signal,
};

use crate::ink::{bounds, contrast, pixel_at};
use crate::phone::{USUAL, enlarge, open};

const PLACE: [f32; 4] = [16.0, 75.0, 40.0, 40.0];
const MIDDLE: [f32; 2] = [36.0, 95.0];

fn page(child: impl Into<Element>) -> Element {
    let line = row().padding(16.0).child(child);
    column().padding_edges(safe_area).child(line)
}

#[test]
fn an_avatar_has_two_letters_that_can_be_read() {
    let mine = Rgba::hex(0x808080);
    for color in [None, Some(mine), Some(Rgba::hex(0xfacc15))] {
        let mut app = open(USUAL, move || {
            let ana = avatar("Ana Ribeiro");
            page(match color {
                Some(color) => ana.color(color),
                None => ana,
            })
        });
        for appearance in [Appearance::Light, Appearance::Dark] {
            app.set_appearance(appearance);
            let inside = [PLACE[0] + 8.0, PLACE[1] + 10.0, 24.0, 20.0];
            let contrast = contrast(&mut app, inside);
            assert!(contrast >= 4.5, "{contrast} on {color:?} in {appearance:?}");
        }
    }
}

#[test]
fn the_letters_stay_in_the_circle_at_any_size_of_text() {
    let mut app = open(USUAL, || page(avatar("Mia Wagner").color(Rgba::BLACK)));
    enlarge(&mut app, 2.0);
    app.settle();
    let window = [0.0, 59.0, 200.0, 120.0];
    let letters = bounds(&mut app, window, |pixel| pixel == Rgba::WHITE.0);
    let [x, y, width, height] = letters.expect("the letters");
    let middle = [x + width / 2.0, y + height / 2.0];
    assert!(width <= 34.0 && height <= 20.0, "{width} by {height}");
    assert!((middle[0] - MIDDLE[0]).abs() <= 1.0 && (middle[1] - MIDDLE[1]).abs() <= 1.5);
}

#[test]
#[cfg_attr(
    not(target_vendor = "apple"),
    ignore = "it is about the fonts of an iPhone"
)]
fn letters_that_may_break_are_whole_at_any_size_of_text() {
    let mut app = open(USUAL, || page(avatar("田中 太郎").color(Rgba::BLACK)));
    let widths = [1.0, 2.0].map(|scale| {
        enlarge(&mut app, scale);
        app.settle();
        let letters = bounds(&mut app, PLACE, |pixel| pixel == Rgba::WHITE.0);
        letters.expect("the letters")[2]
    });
    let is_whole = |width: &f32| (26.0..=32.0).contains(width);
    assert!(widths.iter().all(is_whole), "{widths:?}");
}

#[test]
fn an_image_covers_the_letters_once_it_is_there() {
    let (photo, red) = (signal(None), Rgba::rgb(255, 0, 0));
    let mut app = open(USUAL, move || page(avatar("Ana Ribeiro").image(photo)));
    app.settle();
    assert_ne!(pixel_at(&mut app, [28.0, 95.0]), red.0);
    photo.set(Some(ImageSource::from(blank([8, 8], red))));
    app.settle();
    assert_eq!(pixel_at(&mut app, MIDDLE), red.0);
    let corner = pixel_at(&mut app, [PLACE[0] + 2.0, PLACE[1] + 2.0]);
    assert_eq!(corner, theme::background().0, "it is as round");
    photo.set(None);
    app.settle();
    assert_ne!(pixel_at(&mut app, MIDDLE), red.0);
}

// Of one that is faded, as in a row that is off, where what is under the photo would be seen.
fn faded(photo: Option<Image>) -> Headless {
    let mut app = open(USUAL, move || {
        let ana = avatar("Ana Ribeiro").color(Rgba::BLACK);
        page(Element::from(ana.image(photo.map(ImageSource::from))).disabled(true))
    });
    app.settle();
    app
}

#[test]
fn no_letters_are_seen_through_a_photo() {
    let inside = [PLACE[0] + 8.0, PLACE[1] + 10.0, 24.0, 20.0];
    let differ = |photo| {
        let mut app = faded(photo);
        let middle = pixel_at(&mut app, MIDDLE);
        bounds(&mut app, inside, |pixel| pixel != middle).is_some()
    };
    assert!(differ(None), "there are letters");
    assert!(!differ(Some(blank([8, 8], Rgba::rgb(255, 0, 0)))));
}

#[test]
fn an_avatar_covers_the_one_before_it_in_a_group() {
    let colors = [Rgba::rgb(255, 0, 0), Rgba::rgb(0, 0, 255)];
    for has_image in [[true, true], [true, false], [false, true], [false, false]] {
        let mut app = open(USUAL, move || {
            let people = [0, 1].map(|at| {
                let photo = has_image[at].then(|| blank([8, 8], colors[at]).into());
                let person = avatar("I I").color(colors[at]).image(photo);
                Element::from(person).margin_edges(Insets {
                    left: -12.0 * at as f32,
                    ..Insets::default()
                })
            });
            page(row().children(people))
        });
        app.settle();
        let both = [PLACE[0] + 34.0, MIDDLE[1]];
        let seen = pixel_at(&mut app, both);
        assert_eq!(seen, colors[1].0, "images: {has_image:?}");
    }
}

#[test]
fn an_image_that_cannot_be_read_leaves_the_letters() {
    let file = encode(&blank([4, 4], Rgba::BLACK), Format::Png).expect("a PNG");
    let damaged: &'static [u8] = file[..file.len() / 2].to_vec().leak();
    let looks = [None, Some(ImageSource::Static(damaged))].map(|photo| {
        let mut app = open(USUAL, move || page(avatar("Ana Ribeiro").image(photo)));
        app.settle();
        app.picture()
    });
    assert!(looks[0] == looks[1]);
}

#[test]
fn an_avatar_that_cannot_change_is_as_one_that_can() {
    let photo = || ImageSource::from(blank([8, 8], Rgba::rgb(255, 0, 0)));
    for name in ["Ana Ribeiro", ""] {
        for has_photo in [false, true] {
            let fixed = move || page(avatar(name).image(has_photo.then(photo)));
            let changing = move || {
                let (name, photo) = (signal(name), signal(has_photo.then(photo)));
                page(avatar(name).image(photo))
            };
            let mut apps = [open(USUAL, fixed), open(USUAL, changing)];
            apps.iter_mut().for_each(Headless::settle);
            let is_same = apps[0].picture() == apps[1].picture();
            assert!(is_same, "{name:?}, with a photo: {has_photo}");
        }
    }
}

#[test]
fn a_name_without_letters_shows_a_person() {
    let name = signal(String::new());
    let mut app = open(USUAL, move || page(avatar(name).color(Rgba::BLACK)));
    let ink = |app: &mut _| bounds(app, PLACE, |pixel| pixel == Rgba::WHITE.0);
    let person = ink(&mut app).expect("a person");
    name.set("Ana".into());
    app.settle();
    let letter = ink(&mut app).expect("a letter");
    assert!(person[2] > letter[2] + 2.0, "{person:?}, {letter:?}");
}

#[test]
fn a_row_with_an_avatar_is_read_by_its_name_alone() {
    let app = open(USUAL, || {
        let row = list_row("Ana Ribeiro").leading(avatar("Ana Ribeiro"));
        let button = Element::from(avatar("Bia")).on_tap(|| {});
        column()
            .padding_edges(safe_area)
            .child(row.on_tap(|| {}))
            .child(button.accessibility_label("Profile"))
    });
    assert_eq!(app.read(), ["Ana Ribeiro", "Profile"]);
}
