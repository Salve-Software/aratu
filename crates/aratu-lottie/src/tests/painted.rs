//! What each part of the format looks like, in pictures of a few pixels.

use aratu_ui::Image;
use aratu_ui::images::{Format, encode};

use super::{Picture, movie, picture_at};
use crate::model::Movie;

const RED: &str = r#"{"ty":"fl","c":{"a":0,"k":[1,0,0,1]},"o":{"a":0,"k":100}}"#;
const BLUE: &str = r#"{"ty":"fl","c":{"a":0,"k":[0,0,1,1]},"o":{"a":0,"k":100}}"#;
const WHITE: &str = r#"{"ty":"fl","c":{"a":0,"k":[1,1,1,1]},"o":{"a":0,"k":100}}"#;
const BLACK: &str = r#"{"ty":"fl","c":{"a":0,"k":[0,0,0,1]},"o":{"a":0,"k":100}}"#;

fn rect([x, y, width, height]: [f32; 4]) -> String {
    let center = [x + width / 2.0, y + height / 2.0];
    format!(
        r#"{{"ty":"rc","p":{{"a":0,"k":{center:?}}},"s":{{"a":0,"k":[{width},{height}]}},"r":{{"a":0,"k":0}}}}"#
    )
}

fn path(points: &[[f32; 2]], is_closed: bool) -> String {
    let none = vec![[0.0_f32; 2]; points.len()];
    format!(r#"{{"i":{none:?},"o":{none:?},"v":{points:?},"c":{is_closed}}}"#)
}

fn line(points: &[[f32; 2]]) -> String {
    format!(
        r#"{{"ty":"sh","ks":{{"a":0,"k":{}}}}}"#,
        path(points, false)
    )
}

fn stroke(more: &str) -> String {
    format!(
        r#"{{"ty":"st","c":{{"a":0,"k":[1,0,0]}},"o":{{"a":0,"k":100}},"w":{{"a":0,"k":2}},"lc":1,"lj":1{more}}}"#
    )
}

fn layer(more: &str, shapes: &[&str]) -> String {
    let shapes = shapes.join(",");
    format!(r#"{{"ty":4,"ip":0,"op":100,"st":0{more},"shapes":[{shapes}]}}"#)
}

fn picture(size: [u32; 2], layers: &[String], time: f32) -> Picture {
    let layers = layers.join(",");
    picture_at(movie(size, &format!(r#""layers":[{layers}]"#)), time)
}

fn painted(size: [u32; 2], layers: &[String], time: f32) -> Vec<String> {
    picture(size, layers, time).rows()
}

fn row(width: u32, shapes: &[&str]) -> String {
    painted([width, 1], &[layer("", shapes)], 0.0).remove(0)
}

#[test]
fn a_fill_paints_what_comes_before_it_and_the_first_is_in_front() {
    let [back, front] = [[1.0, 1.0, 3.0, 1.0], [0.0, 0.0, 2.0, 2.0]].map(rect);
    let rows = painted([4, 2], &[layer("", &[&front, RED, &back, BLUE])], 0.0);
    assert_eq!(rows, ["RR..", "RRBB"]);
}

#[test]
fn an_old_file_says_beside_its_outline_that_it_is_closed() {
    let corners = [[1.0, 1.0], [5.0, 1.0], [5.0, 5.0], [1.0, 5.0]];
    let corners = path(&corners, false).replace(r#","c":false"#, "");
    let row = |more: &str| {
        let outline = format!(r#"{{"ty":"sh"{more},"ks":{{"a":0,"k":{corners}}}}}"#);
        painted([6, 6], &[layer("", &[&outline, &stroke("")])], 0.0).remove(3)
    };
    assert_eq!([row(""), row(r#","closed":true"#)], ["....RR", "RR..RR"]);
}

#[test]
fn a_group_moves_and_fades_as_one() {
    let square = rect([0.0, 0.0, 2.0, 1.0]);
    let group = |transform: &str| {
        let shapes = [&*square, RED, &*square, BLUE].join(",");
        format!(r#"{{"ty":"gr","it":[{shapes},{{"ty":"tr",{transform}}}]}}"#)
    };
    let moved = group(r#""p":{"a":0,"k":[1,1]}"#);
    assert_eq!(
        painted([4, 2], &[layer("", &[&moved])], 0.0),
        ["....", ".RR."]
    );
    let faded = group(r#""o":{"a":0,"k":50}"#);
    let faded = picture([2, 1], &[layer("", &[&faded])], 0.0);
    assert_eq!(faded.at([0, 0]), [128, 0, 0, 128], "no blue shows through");
}

#[test]
fn a_line_is_as_wide_as_told_and_trimmed_wherever_the_trim_stands() {
    let way = line(&[[1.0, 2.0], [5.0, 2.0]]);
    let trim = r#"{"ty":"tm","s":{"a":0,"k":0},"e":{"a":0,"k":50},"o":{"a":0,"k":0},"m":1}"#;
    let ink = stroke("");
    let rows = |shapes: &[&str]| painted([6, 4], &[layer("", shapes)], 0.0);
    assert_eq!(
        rows(&[&way, &ink]),
        ["......", ".RRRR.", ".RRRR.", "......"]
    );
    let half = ["......", ".RR...", ".RR...", "......"];
    assert_eq!(rows(&[&way, trim, &ink]), half);
    assert_eq!(rows(&[&way, &ink, trim]), half);
}

#[test]
fn a_line_that_does_not_say_how_it_ends_is_round() {
    let way = line(&[[3.0, 2.0], [5.0, 2.0]]);
    let beyond_its_end = |ink: &str| {
        let shown = picture([8, 4], &[layer("", &[&way, ink])], 0.0);
        shown.at([2, 1])[3]
    };
    assert_eq!(beyond_its_end(&stroke("")), 0);
    let round = beyond_its_end(&stroke("").replace(r#","lc":1,"lj":1"#, ""));
    assert!((180..220).contains(&round), "{round}");
}

#[test]
fn a_trim_goes_over_several_lines_as_over_one() {
    let lines = [1.0, 3.0].map(|y| line(&[[0.0, y], [4.0, y]]));
    let trim = |mode: u32| {
        format!(
            r#"{{"ty":"tm","s":{{"a":0,"k":25}},"e":{{"a":0,"k":75}},"o":{{"a":0,"k":0}},"m":{mode}}}"#
        )
    };
    let rows = |mode| {
        let shapes = [&*lines[0], &*lines[1], &trim(mode), &stroke("")];
        painted([4, 4], &[layer("", &shapes)], 0.0)
    };
    assert_eq!(rows(2), ["..RR", "..RR", "RR..", "RR.."]);
    assert_eq!(rows(1), [".RR."; 4], "or over each of them");
}

#[test]
fn dashes_are_drawn_and_skipped_in_turns() {
    let way = line(&[[0.0, 0.5], [8.0, 0.5]]);
    let dashed = |offset: u32| {
        let part =
            |name: &str, length: u32| format!(r#"{{"n":"{name}","v":{{"a":0,"k":{length}}}}}"#);
        let dashes = [part("d", 2), part("g", 1), part("o", offset)].join(",");
        row(8, &[&way, &stroke(&format!(r#","d":[{dashes}]"#))])
    };
    assert_eq!(dashed(0), "RR.RR.RR");
    assert_eq!(dashed(1), "R.RR.RR.");
}

#[test]
fn corners_are_rounded() {
    let square = rect([0.0, 0.0, 8.0, 8.0]);
    let round = r#"{"ty":"rd","r":{"a":0,"k":4}}"#;
    let round = picture([8, 8], &[layer("", &[&square, round, RED])], 0.0);
    assert!(round.at([0, 0])[3] < 40, "{:?}", round.at([0, 0]));
    assert!(round.at([4, 0])[3] > 235, "{:?}", round.at([4, 0]));
    assert_eq!(round.at([4, 4]), [255, 0, 0, 255]);
}

#[test]
fn a_repeater_copies_shapes_with_their_colors() {
    let square = rect([0.0, 0.0, 1.0, 1.0]);
    let repeater = |more: &str| {
        format!(
            r#"{{"ty":"rp","c":{{"a":0,"k":3}},"o":{{"a":0,"k":0}},"m":1,"tr":{{"p":{{"a":0,"k":[2,0]}}{more}}}}}"#
        )
    };
    assert_eq!(row(6, &[&square, RED, &repeater("")]), "R.R.R.");
    assert_eq!(row(6, &[&square, &repeater(""), RED]), "R.R.R.");
    let fading = repeater(r#","so":{"a":0,"k":100},"eo":{"a":0,"k":0}"#);
    assert_eq!(row(6, &[&square, RED, &fading]), "R.r...");
}

#[test]
fn paths_are_merged() {
    let [one, other] = [[0.0, 0.0, 3.0, 1.0], [2.0, 0.0, 2.0, 1.0]].map(rect);
    let merged = |mode: u32| {
        let merge = format!(r#"{{"ty":"mm","mm":{mode}}}"#);
        row(4, &[&one, &other, &merge, RED])
    };
    assert_eq!(
        [1, 2, 3, 4, 5].map(merged),
        ["RRRR", "RRRR", "RR..", "..R.", "RR.R"]
    );
}

#[test]
fn a_shape_in_another_is_a_hole_by_the_rule_of_its_fill() {
    let [outer, inner] = [[0.0, 0.0, 4.0, 1.0], [1.0, 0.0, 2.0, 1.0]].map(rect);
    let by_rule = |rule: u32| RED.replace(r#""ty":"fl""#, &format!(r#""ty":"fl","r":{rule}"#));
    assert_eq!(row(4, &[&outer, &inner, &by_rule(1)]), "RRRR");
    assert_eq!(row(4, &[&outer, &inner, &by_rule(2)]), "R..R");
}

#[test]
fn a_gradient_goes_from_its_start_to_its_end() {
    let whole = rect([0.0, 0.0, 4.0, 1.0]);
    let gradient = r#"{"ty":"gf","o":{"a":0,"k":100},"t":1,"s":{"a":0,"k":[0,0]},"e":{"a":0,"k":[4,0]},"g":{"p":2,"k":{"a":0,"k":[0,1,0,0,1,0,0,1]}}}"#;
    assert_eq!(row(4, &[&whole, gradient]), "RRBB");
}

#[test]
fn a_layer_hangs_on_its_parent_and_does_not_fade_with_it() {
    let square = rect([0.0, 0.0, 1.0, 1.0]);
    let parent = r#"{"ty":3,"ind":7,"ip":0,"op":1,"ks":{"p":{"a":0,"k":[3,1]},"o":{"a":0,"k":0}}}"#;
    let child = layer(
        r#","parent":7,"ks":{"p":{"a":0,"k":[-1,0]}}"#,
        &[&square, RED],
    );
    assert_eq!(
        painted([4, 2], &[parent.into(), child], 50.0),
        ["....", "..R."]
    );
}

#[test]
fn a_layer_is_there_from_its_first_frame_and_until_its_last() {
    let square = rect([0.0, 0.0, 1.0, 1.0]);
    let brief = layer("", &[&square, RED]).replace(r#""ip":0,"op":100"#, r#""ip":2,"op":4"#);
    let seen = [1.9, 2.0, 3.99, 4.0]
        .map(|time| painted([1, 1], std::slice::from_ref(&brief), time).remove(0));
    assert_eq!(seen, [".", "R", "R", "."]);
    let hidden = layer(r#","hd":true"#, &[&square, RED]);
    assert_eq!(painted([1, 1], &[hidden], 0.0), ["."]);
}

fn moving_square() -> String {
    let ease = r#""o":{"x":[0],"y":[0]},"i":{"x":[1],"y":[1]}"#;
    let keys = format!(r#"[{{"t":0,"s":[0,0],{ease}}},{{"t":4,"s":[4,0]}}]"#);
    let motion = format!(r#","ks":{{"p":{{"a":1,"k":{keys}}}}}"#);
    layer(&motion, &[&rect([0.0, 0.0, 1.0, 1.0]), RED])
}

#[test]
fn a_composition_in_another_has_its_own_time_and_is_cut_at_its_size() {
    let shown = |more: &str, time: f32| {
        let nested = format!(r#"{{"ty":0,"refId":"sea","ip":0,"op":100,"w":3,"h":1{more}}}"#);
        let assets = format!(r#"{{"id":"sea","layers":[{}]}}"#, moving_square());
        let file = format!(r#""assets":[{assets}],"layers":[{nested}]"#);
        picture_at(movie([5, 1], &file), time).rows().remove(0)
    };
    assert_eq!(shown("", 2.0), "..R..");
    assert_eq!(shown("", 4.0), ".....", "past its size");
    assert_eq!(shown(r#","st":2,"sr":2"#, 6.0), "..R..");
    assert_eq!(
        shown(r#","tm":{"a":0,"k":0.1}"#, 6.0),
        ".R...",
        "by seconds"
    );
}

#[test]
fn a_composition_that_is_sent_to_its_end_shows_its_last_moment() {
    let square = layer("", &[&rect([0.0, 0.0, 1.0, 1.0]), RED]);
    let shown = |seconds: f32| {
        let nested = format!(
            r#"{{"ty":0,"refId":"sea","ip":0,"op":100,"w":2,"h":1,"tm":{{"a":0,"k":{seconds}}}}}"#
        );
        let file = format!(r#""assets":[{{"id":"sea","layers":[{square}]}}],"layers":[{nested}]"#);
        picture_at(movie([2, 1], &file), 6.0).rows().remove(0)
    };
    assert_eq!([shown(10.0), shown(10.5)], ["R.", ".."]);
}

#[test]
fn a_solid_is_a_box_in_a_color() {
    let solid = r##"{"ty":1,"ip":0,"op":100,"sw":2,"sh":1,"sc":"#00ff00"}"##;
    assert_eq!(painted([3, 1], &[solid.into()], 0.0), ["GG."]);
}

fn mask(mode: &str, from: f32, to: f32, more: &str) -> String {
    let points = [[from, 0.0], [to, 0.0], [to, 1.0], [from, 1.0]];
    let outline = path(&points, true);
    format!(r#"{{"mode":"{mode}","pt":{{"a":0,"k":{outline}}},"o":{{"a":0,"k":100}}{more}}}"#)
}

#[test]
fn masks_show_a_layer_by_what_they_cover_together() {
    let masked = |masks: &[String]| {
        let masks = format!(r#","hasMask":true,"masksProperties":[{}]"#, masks.join(","));
        let whole = rect([0.0, 0.0, 4.0, 1.0]);
        painted([4, 1], &[layer(&masks, &[&whole, RED])], 0.0).remove(0)
    };
    let plain = |mode, from, to| mask(mode, from, to, "");
    assert_eq!(masked(&[plain("a", 1.0, 3.0)]), ".RR.");
    assert_eq!(masked(&[plain("s", 1.0, 3.0)]), "R..R");
    assert_eq!(masked(&[mask("a", 1.0, 3.0, r#","inv":true"#)]), "R..R");
    assert_eq!(masked(&[plain("n", 1.0, 3.0)]), "RRRR");
    assert_eq!(
        masked(&[plain("a", 0.0, 1.0), plain("a", 3.0, 4.0)]),
        "R..R"
    );
    assert_eq!(
        masked(&[plain("a", 0.0, 3.0), plain("i", 1.0, 4.0)]),
        ".RR."
    );
    let without_a_mode = plain("i", 1.0, 4.0).replace(r#""mode":"i","#, "");
    assert_eq!(masked(&[plain("a", 0.0, 3.0), without_a_mode]), ".RR.");
    assert_eq!(
        masked(&[plain("a", 0.0, 4.0), plain("s", 1.0, 2.0)]),
        "R.RR"
    );
    assert_eq!(
        masked(&[plain("s", 0.0, 4.0), plain("a", 1.0, 2.0)]),
        ".R.."
    );
    assert_eq!(
        masked(&[plain("a", 0.0, 3.0), plain("f", 2.0, 4.0)]),
        "RR.R"
    );
    let grown = mask("a", 1.0, 2.0, r#","x":{"a":0,"k":1}"#);
    assert_eq!(masked(&[grown]), "RRR.");
}

#[test]
fn a_matte_shows_a_layer_by_how_opaque_or_how_light_it_is() {
    let halves = [[0.0, 0.0, 2.0, 1.0], [2.0, 0.0, 2.0, 1.0]].map(rect);
    let light = layer(r#","td":1"#, &[&halves[0], WHITE, &halves[1], BLACK]);
    let middle = layer(r#","td":1"#, &[&rect([1.0, 0.0, 2.0, 1.0]), BLUE]);
    let whole = rect([0.0, 0.0, 4.0, 1.0]);
    let shown = |matte: &String, mode: u32| {
        let below = layer(&format!(r#","tt":{mode}"#), &[&whole, RED]);
        painted([4, 1], &[matte.clone(), below], 0.0).remove(0)
    };
    assert_eq!(shown(&middle, 1), ".RR.");
    assert_eq!(shown(&middle, 2), "R..R");
    assert_eq!(shown(&light, 3), "RR..");
    assert_eq!(shown(&light, 4), "..RR");
}

#[test]
fn a_matte_may_be_any_layer_by_its_number() {
    let whole = rect([0.0, 0.0, 4.0, 1.0]);
    let below = layer(r#","tt":1,"tp":9"#, &[&whole, RED]);
    let matte = layer(r#","ind":9,"td":1"#, &[&rect([0.0, 0.0, 1.0, 1.0]), BLUE]);
    assert_eq!(painted([4, 1], &[below, matte], 0.0), ["R..."]);
}

fn base64(bytes: &[u8]) -> String {
    const LETTERS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let letters = bytes.chunks(3).flat_map(|three| {
        let bits = (0..3).fold(0_u32, |bits, at| {
            bits << 8 | u32::from(three.get(at).copied().unwrap_or(0))
        });
        let letter = move |at: usize| {
            if at > three.len() {
                '='
            } else {
                LETTERS[(bits >> (18 - 6 * at) & 63) as usize] as char
            }
        };
        (0..4).map(letter)
    });
    letters.collect()
}

fn with_picture(size: [u32; 2], texels: &[[u8; 4]], shown: [u32; 2]) -> Movie {
    let image = Image::new(size[0], size[1], texels.concat()).expect("pixels");
    let png = encode(&image, Format::Png).expect("a file");
    let data = format!("data:image/png;base64,{}", base64(&png));
    let [width, height] = shown;
    let asset = format!(r#"{{"id":"flag","w":{width},"h":{height},"e":1,"u":"","p":"{data}"}}"#);
    let layer = r#"{"ty":2,"refId":"flag","ip":0,"op":100}"#;
    let file = format!(r#""assets":[{asset}],"layers":[{layer}]"#);
    let movie = movie([width + 1, height], &file);
    assert!(movie.not_drawn.is_empty(), "{:?}", movie.not_drawn);
    movie
}

#[test]
fn a_picture_in_the_file_is_drawn_at_its_size() {
    let flag = [[255, 0, 0, 255], [0, 0, 255, 255]];
    let movie = with_picture([2, 1], &flag, [4, 2]);
    assert_eq!(picture_at(movie, 0.0).rows(), ["RRBB."; 2]);
}

#[test]
fn a_picture_that_shows_much_smaller_has_no_pattern_of_its_own() {
    let board = (0..64 * 64).map(|at| {
        let level = if (at % 64 + at / 64) % 2 == 0 { 255 } else { 0 };
        [level, level, level, 255]
    });
    let movie = with_picture([64, 64], &board.collect::<Vec<_>>(), [9, 9]);
    let shown = picture_at(movie, 0.0);
    let levels = (0..81).map(|at| shown.at([at % 9, at / 9])[0]);
    let levels: Vec<_> = levels.collect();
    let is_gray = |level: &u8| (126..=130).contains(level);
    assert!(levels.iter().all(is_gray), "{levels:?}");
}

#[test]
fn what_is_not_drawn_is_told_by_name() {
    let fog = layer(
        r#","nm":"Fog","bm":1,"ef":[{"ty":29,"nm":"Blur","en":1},{"ty":5,"nm":"Off","en":0},{"ty":5,"nm":"Slider Control","en":1}]"#,
        &[
            r#"{"ty":"tw"}"#,
            r#"{"ty":"gf","t":3,"g":{"p":1,"k":{"a":0,"k":[0,1,0,0]}}}"#,
        ],
    );
    let arm = layer(
        r#","nm":"Arm","ks":{"r":{"a":0,"k":0,"x":"var $bm_rt;"}}"#,
        &[],
    );
    let sound = r#"{"ty":6,"ip":0,"op":9}"#;
    let bay = r#"{"ty":0,"nm":"Bay","refId":"bay","ip":0,"op":9}"#;
    let sign = r#"{"ty":5,"nm":"Sign","ip":0,"op":9,"t":{"d":{"k":[{"t":0,"s":{"t":"Harbor"}}]}}}"#;
    let photo = r#"{"id":"photo","w":4,"h":2,"e":0,"u":"images/","p":"photo.png"}"#;
    let layers = [fog, arm, sound.into(), bay.into(), sign.into()].join(",");
    let movie = movie(
        [5, 2],
        &format!(r#""assets":[{photo}],"layers":[{layers}]"#),
    );
    let told = [
        "the image “photo”, which is not in the file",
        "layer “Fog”: the effect “Blur”",
        "layer “Fog”: the blend mode Multiply",
        "layer “Fog”: a twist",
        "layer “Fog”: a conic gradient",
        "layer “Arm”: an expression",
        "a layer of sound",
        "layer “Bay”: the composition “bay”, which is not in the file",
        "layer “Sign”: a text without a size",
    ];
    assert_eq!(movie.not_drawn, told);
}
