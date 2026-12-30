//! The names on the way to a shape, and the colors that are for them.

use std::sync::Arc;

use aratu_ui::Rgba;
use aratu_vector::Affine;

use super::{PLAYED, Picture, movie};
use crate::LottieFile;
use crate::paint::{Painter, Place};
use crate::parts::Parts;
use crate::stage::{ROOT, Stage};
use crate::ways::Rule;

const GREEN: Rgba = Rgba::rgb(0, 200, 0);

fn bar(name: &str, x: u32) -> String {
    let fill =
        r#"{"ty":"fl","nm":"Fill 1","c":{"a":0,"k":[1,0,0],"sid":"accent"},"o":{"a":0,"k":100}}"#;
    let shape = format!(r#"{{"ty":"rc","p":{{"a":0,"k":[{x}.5,0.5]}},"s":{{"a":0,"k":[1,1]}}}}"#);
    format!(r#"{{"ty":"gr","nm":"{name}","it":[{shape},{fill},{{"ty":"tr"}}]}}"#)
}

fn boat(more: &str) -> String {
    let inside = [bar("Hull", 0), bar("Mast", 1)].join(",");
    let group = format!(r#"{{"ty":"gr","nm":"Boat","it":[{inside},{{"ty":"tr"}}]}}"#);
    format!(
        r#"{{"ty":4,"ip":0,"op":100,{more}"shapes":[{group},{}]}}"#,
        bar("Hull/Old", 2)
    )
}

fn fleet() -> String {
    let shown = |name: &str, y: u32| {
        format!(
            r#"{{"ty":0,"nm":"{name}","refId":"boat","ip":0,"op":100,"w":3,"h":1,"ks":{{"p":{{"a":0,"k":[0,{y}]}}}}}}"#
        )
    };
    let layers = [shown("Left", 0), shown("Right", 1)].join(",");
    let comp = boat(r#""nm":"Hull","#);
    format!(r#""assets":[{{"id":"boat","layers":[{comp}]}}],"layers":[{layers}]"#)
}

fn colored(names: &[&str]) -> Vec<String> {
    let movie = Arc::new(movie([3, 2], &fleet()));
    let rules = || names.iter().map(|name| Rule::of(name, &movie)).collect();
    let colors = vec![GREEN; names.len()];
    let (stage, nodes) = Stage::new(Arc::clone(&movie), PLAYED, rules());
    let moment = stage.at(0.0);
    let mut painter = Painter::new(&stage, &moment, &colors);
    let map = Affine::default();
    let whole = painter.nodes(&nodes, Place { within: ROOT, map });
    let whole = Picture::of(&painter.finish(whole, movie.size)).rows();
    let parts = Parts::new(Arc::clone(&movie), PLAYED, rules());
    let moment = parts.stage.at(0.0);
    let mut painter = Painter::new(&parts.stage, &moment, &colors);
    let in_parts = painter.all(&parts.sprites, map);
    let in_parts = Picture::of(&painter.finish(in_parts, movie.size)).rows();
    assert_eq!(whole, in_parts, "{names:?}");
    whole
}

#[test]
fn a_way_ends_with_the_names_that_are_given() {
    assert_eq!(colored(&[]), ["RRR", "RRR"]);
    assert_eq!(colored(&["Fill 1"]), ["GGG", "GGG"]);
    assert_eq!(
        colored(&["accent"]),
        ["GGG", "GGG"],
        "a color that has a name"
    );
    assert_eq!(colored(&["Mast/Fill 1"]), ["RGR", "RGR"]);
    assert_eq!(colored(&["Boat/Hull/Fill 1"]), ["GRR", "GRR"]);
    assert_eq!(
        colored(&["Boat/Fill 1"]),
        ["RRR", "RRR"],
        "one is between them"
    );
    assert_eq!(colored(&["Boat/Mast/accent"]), ["RGR", "RGR"]);
}

#[test]
fn a_composition_that_is_shown_twice_has_two_ways() {
    assert_eq!(colored(&["Left"]), ["GGG", "RRR"]);
    assert_eq!(colored(&["Right/Hull/Boat/Mast"]), ["RRR", "RGR"]);
    let all = ["Left", "Right/Hull/Boat/Mast/Fill 1"];
    assert_eq!(colored(&all), ["GGG", "RGR"]);
}

#[test]
fn a_name_may_have_the_sign_that_is_between_them() {
    assert_eq!(colored(&["Hull/Old"]), ["RRG", "RRG"]);
    assert_eq!(colored(&["Hull/Old/Fill 1"]), ["RRG", "RRG"]);
    assert_eq!(colored(&["Left/Hull/Hull/Old"]), ["RRG", "RRR"]);
    assert_eq!(colored(&["Old/Fill 1"]), ["RRR", "RRR"], "it is no name");
}

#[test]
fn a_file_lists_the_ways_to_all_that_has_a_name() {
    let file = LottieFile(Arc::new(movie(
        [3, 2],
        &format!(r#""layers":[{}]"#, boat("")),
    )));
    let expected = [
        "Boat",
        "Boat/Hull",
        "Boat/Hull/Fill 1",
        "Boat/Mast",
        "Boat/Mast/Fill 1",
        "Hull/Old",
        "Hull/Old/Fill 1",
    ];
    assert_eq!(file.paths(), expected, "and nothing of a layer without one");
}
