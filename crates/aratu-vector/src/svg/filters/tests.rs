use crate::{Drawing, Rasterizer};

const SRGB: &str = "color-interpolation-filters='sRGB'";
const CARD: &str = "<rect x='20' y='20' width='60' height='60' fill='#D9D9D9'/>";

struct Painted(Vec<u8>);

impl Painted {
    fn at(&self, x: usize, y: usize) -> [u8; 4] {
        let at = (y * 100 + x) * 4;
        self.0[at..at + 4].try_into().expect("a pixel")
    }
}

fn paint(definitions: &str, body: &str) -> Painted {
    let svg = format!("<svg viewBox='0 0 100 100'>{definitions}{body}</svg>");
    Painted(Drawing::parse(&svg).expect("a drawing").paint([100; 2]))
}

fn filtered(more: &str, steps: &str, body: &str) -> Painted {
    let whole = "filterUnits='userSpaceOnUse' x='0' y='0' width='100' height='100'";
    let filter = format!("<defs><filter id='f' {whole} {more}>{steps}</filter></defs>");
    paint(&filter, &format!("<g filter='url(#f)'>{body}</g>"))
}

#[test]
fn the_shadow_that_figma_exports_is_under_its_card() {
    let steps = "<feFlood flood-opacity='0' result='BackgroundImageFix'/>
        <feColorMatrix in='SourceAlpha' type='matrix'
            values='0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 127 0' result='hardAlpha'/>
        <feOffset dy='8'/><feGaussianBlur stdDeviation='2'/>
        <feComposite in2='hardAlpha' operator='out'/>
        <feColorMatrix type='matrix' values='0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0.5 0'/>
        <feBlend mode='normal' in2='BackgroundImageFix' result='effect1_dropShadow'/>
        <feBlend mode='normal' in='SourceGraphic' in2='effect1_dropShadow' result='shape'/>";
    let card = filtered(SRGB, steps, CARD);
    assert_eq!(card.at(50, 50), [0xd9, 0xd9, 0xd9, 255]);
    let below = card.at(50, 81);
    assert!(
        below[3].abs_diff(128) <= 2 && below[..3] == [0; 3],
        "{below:?}"
    );
    let edge = [87, 88].map(|y| u16::from(card.at(50, y)[3]));
    assert!((edge[0] + edge[1]).abs_diff(128) <= 4, "{edge:?}");
    assert_eq!([card.at(50, 10), card.at(50, 97)], [[0; 4]; 2]);
}

#[test]
fn a_shadow_inside_is_darker_at_the_edge_that_it_comes_from() {
    let steps = "<feColorMatrix in='SourceAlpha' type='matrix'
            values='0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 127 0' result='hardAlpha'/>
        <feOffset dy='6'/><feGaussianBlur stdDeviation='2'/>
        <feComposite in2='hardAlpha' operator='arithmetic' k2='-1' k3='1'/>
        <feColorMatrix type='matrix' values='0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0 0.5 0'/>
        <feBlend mode='normal' in2='SourceGraphic'/>";
    let card = filtered(SRGB, steps, CARD);
    let [top, middle] = [21, 50].map(|y| card.at(50, y));
    assert!(top[0].abs_diff(0xd9 / 2) <= 2 && top[3] == 255, "{top:?}");
    assert_eq!(middle, [0xd9, 0xd9, 0xd9, 255]);
    assert_eq!(card.at(50, 15), [0; 4], "it stays inside");
}

#[test]
fn colors_are_blurred_as_light_unless_they_are_told_not_to() {
    let halves = "<path d='M0 0H50V100H0Z' fill='#fff'/><path d='M50 0H100V100H50Z'/>";
    let steps = "<feGaussianBlur stdDeviation='9 0'/>";
    let middle = |more: &str| filtered(more, steps, halves).at(50, 50)[0];
    assert!(middle(SRGB).abs_diff(125) <= 3, "{}", middle(SRGB));
    assert!(middle("").abs_diff(185) <= 4, "{}", middle(""));
}

#[test]
fn a_shadow_goes_the_way_that_its_group_is_turned() {
    let filter = "<filter id='f'><feDropShadow dx='20' dy='0' stdDeviation='0'/></filter>";
    let card = "<rect x='30' y='30' width='20' height='20' fill='red' filter='url(#f)'/>";
    let straight = paint(filter, card);
    assert_eq!(straight.at(51, 40), [0, 0, 0, 255]);
    let region = "x='-1' y='-1' width='3' height='3'";
    let filter = filter.replace("<filter", &format!("<filter {region}"));
    let turned = paint(
        &filter,
        &format!("<g transform='rotate(90 50 50)'>{card}</g>"),
    );
    assert_eq!(turned.at(60, 40), [255, 0, 0, 255]);
    assert_eq!(
        [turned.at(60, 60), turned.at(40, 40)],
        [[0, 0, 0, 255], [0; 4]]
    );
}

#[test]
fn a_shadow_by_the_function_of_css_is_the_same() {
    let color = "flood-color='#2563eb' flood-opacity='.5'";
    let tag = format!("<feDropShadow dx='3' dy='5' stdDeviation='4' {color}/>");
    let by_tag = filtered(SRGB, &tag, CARD);
    for shadow in [
        "3px 5px 4px rgba(37, 99, 235, .5)",
        "rgba(37, 99, 235, .5) 3px 5px 4px",
    ] {
        let by_css = paint(
            "",
            &format!("<g style='filter: drop-shadow({shadow})'>{CARD}</g>"),
        );
        for place in [(50, 84), (82, 50), (50, 50), (90, 90)] {
            let [one, other] = [&by_tag, &by_css].map(|painted| painted.at(place.0, place.1));
            assert_eq!(one, other, "{shadow} at {place:?}");
        }
    }
}

#[test]
fn what_a_filter_does_not_know_is_left_as_it_was() {
    let plain = paint("", CARD);
    for steps in ["<feTurbulence baseFrequency='.1'/>", "<feOffset/>"] {
        assert_eq!(filtered("", steps, CARD).0, plain.0, "{steps}");
    }
    let nowhere = paint("", &format!("<g filter='url(#nowhere)'>{CARD}</g>"));
    assert_eq!(nowhere.0, plain.0);
    let empty = filtered("", "", CARD);
    assert!(
        empty.0.iter().all(|value| *value == 0),
        "nothing makes nothing"
    );
}

#[test]
fn colors_are_changed_by_numbers_and_tables() {
    let red = "<rect width='100' height='100' fill='#c83c14'/>";
    for (step, expected) in [
        (
            "<feColorMatrix type='saturate' values='0'/>",
            [87, 87, 87, 255],
        ),
        (
            "<feColorMatrix type='hueRotate' values='180'/>",
            [0, 113, 153, 255],
        ),
        (
            "<feColorMatrix values='0 1 0 0 0 1 0 0 0 0 0 0 0 0 1 0 0 0 .5 0'/>",
            [30, 100, 128, 128],
        ),
        (
            "<feComponentTransfer><feFuncR type='table' tableValues='1 0'/>
             <feFuncG type='linear' slope='2' intercept='.1'/>
             <feFuncB type='discrete' tableValues='1 .5'/></feComponentTransfer>",
            [55, 146, 255, 255],
        ),
    ] {
        let made = filtered(SRGB, step, red).at(50, 50);
        let is_near = made
            .iter()
            .zip(expected)
            .all(|(made, one)| made.abs_diff(one) <= 1);
        assert!(is_near, "{step}: {made:?}, not {expected:?}");
    }
}

#[test]
fn two_pictures_are_put_together_by_what_they_cover() {
    let body = "<rect x='0' y='0' width='60' height='100' fill='red'/>";
    let blue = "<feFlood flood-color='blue' result='blue'/>
        <feOffset in='SourceGraphic' dx='40' result='aside'/>
        <feComposite in='blue' in2='aside' operator='in' result='right'/>";
    let (red, blue_one, none) = ([255, 0, 0, 255], [0, 0, 255, 255], [0; 4]);
    for (how, [left, both, right]) in [
        ("over", [red, red, blue_one]),
        ("in", [none, red, none]),
        ("out", [red, none, none]),
        ("atop", [none, red, blue_one]),
        ("xor", [red, none, blue_one]),
        ("lighter", [red, [255, 0, 255, 255], blue_one]),
    ] {
        let step = format!("{blue}<feComposite in='SourceGraphic' in2='right' operator='{how}'/>");
        let made = filtered(SRGB, &step, body);
        let places = [20, 50, 80].map(|x| made.at(x, 50));
        assert_eq!(places, [left, both, right], "{how}");
    }
}

#[test]
fn colors_are_mixed_with_what_is_under_them() {
    let above = "<rect width='100' height='100' fill='rgb(204, 51, 128)'/>";
    for (mode, expected) in [
        ("multiply", [82, 41, 128]),
        ("screen", [224, 214, 255]),
        ("darken", [102, 51, 128]),
        ("lighten", [204, 204, 255]),
        ("overlay", [163, 173, 255]),
        ("hard-light", [194, 82, 255]),
        ("soft-light", [138, 180, 255]),
        ("color-dodge", [255, 255, 255]),
        ("color-burn", [64, 0, 255]),
        ("difference", [102, 153, 127]),
        ("exclusion", [143, 173, 127]),
    ] {
        let step = format!(
            "<feFlood flood-color='rgb(102, 204, 255)'/><feBlend in='SourceGraphic' mode='{mode}'
             in2='under'/>"
        );
        let step = step.replace("/><feBlend", " result='under'/><feBlend");
        let [red, green, blue, _] = filtered(SRGB, &step, above).at(50, 50);
        let made = [red, green, blue];
        let is_near = made
            .iter()
            .zip(expected)
            .all(|(made, one)| made.abs_diff(one) <= 1);
        assert!(is_near, "{mode}: {made:?}, not {expected:?}");
    }
}

#[test]
fn an_icon_with_a_shadow_covers_what_that_does() {
    let svg = "<svg viewBox='0 0 24 24'><filter id='f' x='0' y='0' width='24' height='24'
        filterUnits='userSpaceOnUse'><feDropShadow dy='6' stdDeviation='0'
        flood-opacity='.5'/></filter><path d='M4 4H20V12H4Z' filter='url(#f)'/></svg>";
    let icon = Drawing::parse(svg).expect("an icon");
    let mut rasterizer = Rasterizer::default();
    let mask = icon.cover([0.0; 2], [24.0; 2], 64, &mut rasterizer);
    let mask = mask.expect("something");
    let at = |x: u32, y: u32| mask.texels[((y * mask.width) + x) as usize];
    assert_eq!((mask.width, mask.height), (24, 24));
    assert_eq!([at(12, 8), at(12, 15), at(12, 20)], [255, 128, 0]);
}
