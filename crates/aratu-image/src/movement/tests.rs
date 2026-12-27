//! Files that move, in every format. In all of them a red square gets a blue quarter for 50 ms, and
//! then a green pixel in its first corner.

use super::*;
use crate::{Fit, Frame, OwnSize, Size};

const GIF: &[u8] = include_bytes!("../../tests/fixtures/moving.gif");
const WEBP: &[u8] = include_bytes!("../../tests/fixtures/moving.webp");
const APNG: &[u8] = include_bytes!("../../tests/fixtures/moving.png");
const INTERLACED: &[u8] = include_bytes!("../../tests/fixtures/interlaced.png");
const CLEAR_AROUND: &[u8] = include_bytes!("../../tests/fixtures/clear.webp");
const EVERY_FILE: [&[u8]; 5] = [GIF, WEBP, APNG, INTERLACED, CLEAR_AROUND];

type Texel = [u8; 4];

const RED: Texel = [220, 30, 30, 255];
const BLUE: Texel = [30, 30, 220, 255];
const GREEN: Texel = [30, 200, 30, 255];
const CLEAR: Texel = [0; 4];
const WHOLE: Form = Form::Colors(Size::Whole);
const ONCE: [([Texel; 3], u128); 3] = [
    ([RED, RED, RED], 100),
    ([RED, RED, BLUE], 50),
    ([GREEN, RED, RED], 100),
];

fn system_that_goes_by_sizes(still: &[u8], size: &dyn Fn(u32, u32) -> (u32, u32)) -> Option<Image> {
    assert_eq!((&still[..6], still.last()), (&b"GIF89a"[..], Some(&b';')));
    let [width, height] = (gif::FORMAT.size)(still)?;
    assert_eq!(size(width, height), (width, height));
    let texels = match [width, height] {
        [8, 8] => vec![RED; 64],
        [4, 4] => vec![BLUE; 16],
        [2, 1] => vec![GREEN, CLEAR],
        _ => return None,
    };
    Image::new(width, height, texels.into_flattened())
}

fn open(file: impl AsRef<[u8]> + Send + Sync + 'static, form: &Form) -> Option<Movement> {
    let file: File = Arc::new(file);
    Movement::open(&file, form, Some(system_that_goes_by_sizes))
}

fn image_of(shot: Shot) -> (Image, u128) {
    let (Made::Colors(image) | Made::Middle(image, _)) = shot.made else {
        panic!("a shape does not move");
    };
    (image, shot.lasts.as_millis())
}

fn first_two_and_last(shot: Shot) -> ([Texel; 3], u128) {
    let (image, lasts) = image_of(shot);
    let pixels = image.pixels();
    let texels = pixels.as_chunks().0;
    ([texels[0], texels[1], texels[texels.len() - 1]], lasts)
}

fn changed(file: &[u8], at: usize, other: &[u8]) -> Vec<u8> {
    let mut file = file.to_vec();
    file[at..at + other.len()].copy_from_slice(other);
    file
}

fn place_of(file: &[u8], part: &[u8], which: usize) -> usize {
    let mut parts = file.windows(part.len()).enumerate();
    let place = parts.by_ref().filter(|(_, it)| *it == part).nth(which);
    place.expect("a part of the file").0
}

#[test]
fn each_frame_has_all_that_shows_then() {
    for file in [GIF, APNG, INTERLACED] {
        let shots: Vec<_> = open(file, &WHOLE)
            .expect("it moves")
            .take(6)
            .map(first_two_and_last)
            .collect();
        assert_eq!(shots[..3], ONCE);
        assert_eq!(shots[3..], ONCE, "and again");
    }
}

#[test]
fn a_webp_has_its_frames_as_still_files() {
    let mut at = 12;
    let parts: Vec<_> = std::iter::from_fn(|| (webp::FORMAT.take_next)(WEBP, &mut at)).collect();
    let places = parts.iter().map(|part| {
        let Place { corner, size, .. } = part.place;
        (corner, size, part.lasts.as_millis())
    });
    let expected = [
        ([0, 0], [8, 8], 100),
        ([4, 4], [4, 4], 50),
        ([0, 0], [8, 8], 100),
    ];
    assert_eq!(places.collect::<Vec<_>>(), expected);
    for Part { still, .. } in &parts {
        assert_eq!(
            (&still[..4], &still[8..16]),
            (&b"RIFF"[..], &b"WEBPVP8L"[..])
        );
        let length = u32::from_le_bytes(part_of(still, 4).expect("a length"));
        assert_eq!(length as usize, still.len() - 8);
    }
}

#[test]
fn a_part_of_a_webp_that_is_clear_in_places_tells_so_in_its_still_file() {
    let frame = [
        &[1, 0, 0, 2, 0, 0, 3, 0, 0, 4, 0, 0, 40, 0, 0, 3][..],
        b"ALPHand more",
    ];
    let frame = frame.concat();
    let length = (frame.len() as u32).to_le_bytes();
    let file = [&b"RIFF\0\0\0\0WEBPANMF"[..], &length, &frame].concat();
    let part = (webp::FORMAT.take_next)(&file, &mut 12).expect("a frame");
    let place = Place {
        corner: [2, 4],
        size: [4, 5],
        covers: true,
        leaves: canvas::Leaves::Nothing,
    };
    assert_eq!((part.place, part.lasts.as_millis()), (place, 40));
    let header = b"VP8X\x0a\0\0\0\x10\0\0\0\x03\0\0\x04\0\0ALPHand more";
    assert_eq!(part.still[12..], header[..]);
}

// The platforms check that they read these.
#[test]
fn a_frame_is_cut_out_as_a_still_file() {
    let second = |format: &Format, file: &[u8]| {
        let mut at = (format.first)(file).expect("a first frame");
        let mut parts = std::iter::from_fn(|| (format.take_next)(file, &mut at));
        parts.nth(1).expect("a second frame").still
    };
    let cut = include_bytes!("../../tests/fixtures/cut.gif");
    assert_eq!(second(&gif::FORMAT, GIF), cut);
    let cut = include_bytes!("../../tests/fixtures/cut.webp");
    assert_eq!(second(&webp::FORMAT, WEBP), cut);
    let cut = include_bytes!("../../tests/fixtures/cut-clear.webp");
    assert_eq!(second(&webp::FORMAT, CLEAR_AROUND), cut);
}

#[test]
fn a_file_tells_how_many_times_it_plays() {
    assert_eq!((gif::FORMAT.plays_if_it_moves)(GIF), Some(Plays::Forever));
    assert_eq!((webp::FORMAT.plays_if_it_moves)(WEBP), Some(Plays::Forever));
    let thrice = changed(GIF, place_of(GIF, b"2.0", 0) + 5, &[2]);
    assert_eq!(
        (gif::FORMAT.plays_if_it_moves)(&thrice),
        Some(Plays::Times(3))
    );
    let twice = changed(WEBP, place_of(WEBP, b"ANIM", 0) + 12, &[2]);
    assert_eq!(
        (webp::FORMAT.plays_if_it_moves)(&twice),
        Some(Plays::Times(2))
    );
    let once = changed(APNG, place_of(APNG, b"acTL", 0) + 8, &[0, 0, 0, 1]);
    assert_eq!(
        (apng::FORMAT.plays_if_it_moves)(&once),
        Some(Plays::Times(1))
    );
    assert_eq!(open(thrice, &WHOLE).expect("it moves").count(), 9);
    assert_eq!(open(once, &WHOLE).expect("it moves").count(), 3);
}

#[test]
fn a_file_with_one_frame_does_not_move() {
    let one = [&GIF[..place_of(GIF, b",", 1) - 8], b";"].concat();
    assert!(open(one, &WHOLE).is_none());
    assert!(open(&WEBP[..place_of(WEBP, b"ANMF", 1)], &WHOLE).is_none());
    assert!(open(changed(WEBP, 20, &[0x10]), &WHOLE).is_none());
    let count = place_of(APNG, b"acTL", 0) + 4;
    assert!(open(changed(APNG, count, &[0, 0, 0, 1]), &WHOLE).is_none());
    assert!(open(include_bytes!("../../tests/fixtures/halves.jpg"), &WHOLE).is_none());
}

#[test]
fn the_picture_for_who_shows_no_movement_is_left_out() {
    let before = place_of(APNG, b"fcTL", 0) - 4;
    let picture = b"\0\0\0\x01IDAT\x07\0\0\0\0";
    let file = [&APNG[..before], picture, &APNG[before..]].concat();
    let shots = open(file, &WHOLE)
        .expect("it moves")
        .take(3)
        .map(first_two_and_last);
    assert_eq!(shots.collect::<Vec<_>>(), ONCE);
}

#[test]
fn what_a_frame_has_past_the_side_is_cut_off() {
    let corner = place_of(GIF, b",", 1) + 1;
    let file = changed(GIF, corner, &[6, 0, 5, 0]);
    let second = open(file, &WHOLE).expect("it moves").nth(1);
    let (image, _) = image_of(second.expect("a second frame"));
    let pixels = image.pixels();
    let blue = pixels.as_chunks().0.iter().filter(|texel| **texel == BLUE);
    assert_eq!(blue.count(), 2 * 3);
}

#[test]
fn a_frame_is_as_small_as_it_is_shown() {
    let small = Form::Colors(Size::Covering(2, 2));
    let second = open(APNG, &small).expect("it moves").nth(1);
    let (image, _) = image_of(second.expect("a second frame"));
    assert_eq!((image.width(), image.height()), (2, 2));
    assert_eq!(image.pixels().as_chunks().0, [RED, RED, RED, BLUE]);
}

#[test]
fn a_frame_at_its_own_size_takes_as_many_points_as_a_still_image() {
    let middle = Middle::new(OwnSize::new(2.0, 4.0), [100.0; 2]);
    let first = open(APNG, &Form::Middle(middle)).expect("it moves").next();
    let Some(Made::Middle(image, points)) = first.map(|shot| shot.made) else {
        panic!("the middle of a first frame");
    };
    let still = middle.decode(APNG, None).expect("a PNG");
    assert_eq!((points, image.width()), ([2.0; 2], 4));
    assert_eq!((image, points), still);
}

#[test]
fn what_it_keeps_is_its_file_and_its_canvas() {
    let movement = open(APNG, &WHOLE).expect("it moves");
    assert_eq!(movement.bytes(), APNG.len() + 8 * 8 * 4);
}

#[test]
fn a_shape_does_not_move() {
    let shape = Form::Coverage(Frame::new([8.0; 2], Fit::Fill));
    assert!(open(APNG, &shape).is_none());
}

#[test]
fn a_damaged_file_ends_and_does_not_stop_the_app() {
    fn any(_: &[u8], _: &dyn Fn(u32, u32) -> (u32, u32)) -> Option<Image> {
        Image::new(3, 2, [7; 24])
    }
    let small = Form::Colors(Size::Within(16, 16));
    for file in EVERY_FILE {
        aratu_damage::read_damaged(file, |copy| {
            let copy: File = Arc::new(copy.to_vec());
            let movement = Movement::open(&copy, &small, Some(any));
            let is_quick = |it: &Movement| it.canvas.size().iter().all(|side| *side <= 512);
            if let Some(movement) = movement.filter(is_quick) {
                assert!(movement.take(100).count() <= 100);
            }
        });
    }
}
