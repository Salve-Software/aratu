//! How movies are taken apart, and that the parts together are the whole again.

use std::sync::Arc;

use super::{movie, picture_at, taken_apart};
use crate::sprite::Sprite;
use crate::stage::{ROOT, Stage};

const EASE: &str = r#""o":{"x":[0],"y":[0]},"i":{"x":[1],"y":[1]}"#;

fn square(color: &str, x: f32) -> String {
    format!(
        r#"{{"ty":"gr","it":[{{"ty":"rc","p":{{"a":0,"k":[{x},2]}},"s":{{"a":0,"k":[2,2]}},"r":{{"a":0,"k":0}}}},{{"ty":"fl","c":{{"a":0,"k":{color}}},"o":{{"a":0,"k":100}}}},{{"ty":"tr"}}]}}"#
    )
}

fn layer(more: &str, shapes: &str) -> String {
    format!(r#"{{"ty":4,"ip":0,"op":100{more},"shapes":[{shapes}]}}"#)
}

fn keys(name: &str, from: &str, to: &str) -> String {
    format!(r#""{name}":{{"a":1,"k":[{{"t":10,"s":{from},{EASE}}},{{"t":50,"s":{to}}}]}}"#)
}

fn sprites(layers: &[String]) -> (Stage, Vec<Sprite>) {
    let layers = layers.join(",");
    taken_apart(Arc::new(movie(
        [40, 30],
        &format!(r#""layers":[{layers}]"#),
    )))
}

fn kinds(sprites: &[Sprite]) -> Vec<&'static str> {
    let kind = |sprite: &Sprite| match (sprite.is_still, sprite.space == ROOT) {
        (true, true) => "stays",
        (true, false) => "moves",
        (false, _) => "changes",
    };
    sprites.iter().map(kind).collect()
}

#[test]
fn what_only_moves_is_a_sprite_that_is_painted_once() {
    let red = square("[1,0,0]", 5.0);
    let moving = layer(
        &format!(r#","ks":{{{}}}"#, keys("p", "[0,0]", "[20,9]")),
        &red,
    );
    let fading = layer(&format!(r#","ks":{{{}}}"#, keys("o", "[0]", "[100]")), &red);
    let still = layer("", &red);
    let (_, all) = sprites(&[moving.clone(), fading, still.clone(), still]);
    assert_eq!(kinds(&all), ["stays", "stays", "moves"]);
    assert_eq!(all[0].nodes.len(), 2, "what stays beside each other is one");
    assert!(all[0].veil.is_none() && all[1].veil.is_some());
    assert_eq!(all[2].bounds, [[4.0, 1.0], [6.0, 3.0]]);
}

#[test]
fn a_group_that_moves_in_a_layer_is_a_sprite_too() {
    let turning = square("[0,0,1]", 5.0).replace(
        r#"{"ty":"tr"}"#,
        &format!(r#"{{"ty":"tr",{}}}"#, keys("r", "[0]", "[90]")),
    );
    let shapes = [square("[1,0,0]", 5.0), turning, square("[0,1,0]", 9.0)].join(",");
    let (_, all) = sprites(&[layer("", &shapes)]);
    assert_eq!(kinds(&all), ["stays", "moves", "stays"]);
}

#[test]
fn what_changes_is_painted_apart_from_what_does_not() {
    let growing = format!(
        r#"{{"ty":"el","p":{{"a":0,"k":[9,9]}},{}}},{{"ty":"fl","c":{{"a":0,"k":[1,0,0]}},"o":{{"a":0,"k":100}}}}"#,
        keys("s", "[2,2]", "[16,16]")
    );
    let (stage, all) = sprites(&[layer("", &square("[0,0,1]", 5.0)), layer("", &growing)]);
    assert_eq!(kinds(&all), ["changes", "stays"]);
    let [low, high] = all[0].bounds;
    assert!(low[0] <= 1.0 && high[0] >= 17.0, "{low:?} to {high:?}");
    let is_quiet = |from, to| {
        let span = stage.span([from, to]);
        span.is_still(&stage, &all[0].nodes[0], all[0].space)
    };
    let quiet = [(0.0, 10.0), (9.0, 11.0), (30.0, 31.0), (50.0, 99.0)];
    let quiet = quiet.map(|(from, to)| is_quiet(from, to));
    assert_eq!(quiet, [true, false, false, true]);
}

#[test]
fn the_parts_of_a_movie_are_the_whole() {
    let red = square("[1,0,0]", 5.0);
    let parent = format!(
        r#"{{"ty":3,"ind":1,"ip":0,"op":100,"ks":{{{},{}}}}}"#,
        keys("p", "[0,0]", "[20,9]"),
        keys("s", "[100,100]", "[200,50]")
    );
    let child = layer(
        &format!(r#","parent":1,"ks":{{{}}}"#, keys("r", "[0]", "[45]")),
        &[red.clone(), square("[0,1,0]", 6.0)].join(","),
    );
    let nested = r#"{"ty":0,"refId":"sea","ip":5,"op":60,"st":3,"w":20,"h":30,"ks":{"p":{"a":0,"k":[8,4]}}}"#;
    let sea = format!(
        r#"{{"id":"sea","layers":[{},{}]}}"#,
        layer(
            &format!(r#","ks":{{{}}}"#, keys("p", "[-9,0]", "[30,0]")),
            &red
        ),
        layer("", &square("[0,0,1]", 5.0))
    );
    let file = format!(r#""assets":[{sea}],"layers":[{parent},{child},{nested}]"#);
    let taken = taken_apart(Arc::new(movie([40, 30], &file)));
    assert_eq!(kinds(&taken.1), ["stays", "moves", "moves"]);
    assert!(taken.1[1].clip.is_some(), "it leaves its composition");
    for time in [0.0, 7.0, 12.0, 31.0, 44.4, 61.0] {
        let whole = picture_at(movie([40, 30], &file), time).rows();
        let whole = whole.concat().to_ascii_uppercase();
        assert!(whole.contains('R') && whole.contains('G'), "at {time}");
    }
}

#[test]
fn of_a_background_that_pans_only_what_comes_in_sight_is_a_picture() {
    let wide = square("[0,0,1]", 0.0).replace(r#""k":[2,2]"#, r#""k":[4000,3000]"#);
    let pan = format!(r#","ks":{{{}}}"#, keys("p", "[0,0]", "[-20,0]"));
    let (_, all) = sprites(&[layer(&pan, &wide)]);
    assert_eq!(kinds(&all), ["moves"]);
    let [low, high] = all[0].bounds;
    assert!(low[0] <= 0.0 && low[1] <= 0.0 && high[0] >= 60.0 && high[1] >= 30.0);
    assert!(
        low[0] > -20.0 && high[0] < 80.0 && high[1] < 40.0,
        "{low:?} {high:?}"
    );
}

#[test]
fn what_never_comes_in_sight_is_left_out() {
    let far = layer(r#","ks":{"p":{"a":0,"k":[90,0]}}"#, &square("[0,0,1]", 5.0));
    let passing = keys("p", "[-9,0]", "[90,0]");
    let passing = layer(&format!(r#","ks":{{{passing}}}"#), &square("[1,0,0]", 5.0));
    let away = keys("p", "[50,0]", "[90,0]");
    let away = layer(&format!(r#","ks":{{{away}}}"#), &square("[1,0,0]", 5.0));
    let (_, all) = sprites(&[far, passing, away]);
    assert_eq!(kinds(&all), ["moves"]);
}

#[test]
fn what_is_there_for_half_a_frame_is_not_lost() {
    let flash = r#""o":{"a":1,"k":[{"t":0,"s":[0],"h":1},{"t":11,"s":[100],"h":1},{"t":11.5,"s":[0],"h":1}]}"#;
    let shape = square("[1,0,0]", 5.0).replace(r#""o":{"a":0,"k":100}"#, flash);
    let file = format!(r#""layers":[{}]"#, layer("", &shape));
    let at = |time| picture_at(movie([40, 30], &file), time).at([5, 2]);
    assert_eq!(
        [10.9, 11.2, 11.6].map(at),
        [[0; 4], [255, 0, 0, 255], [0; 4]]
    );
}
