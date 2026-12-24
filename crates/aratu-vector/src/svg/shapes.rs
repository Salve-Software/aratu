//! The paths of the basic shapes.

use super::tags::Tag;
use crate::numbers::{Reader, leading_number};
use crate::path::{push_ellipse, push_rect};
use crate::{PathCommand, parse_path};

pub(super) fn read_shape(tag: &Tag, out: &mut Vec<PathCommand>) {
    let side = |name| tag.get(name).and_then(leading_number).unwrap_or(0.0);
    match tag.name {
        "path" => parse_path(tag.get("d").unwrap_or_default(), out),
        "circle" | "ellipse" => {
            let radii = match tag.name {
                "circle" => [side("r"); 2],
                _ => [side("rx"), side("ry")],
            };
            if radii[0] > 0.0 && radii[1] > 0.0 {
                push_ellipse([side("cx"), side("cy")], radii, out);
            }
        }
        "rect" => {
            let size = [side("width"), side("height")];
            let round = ["rx", "ry"].map(|name| tag.get(name).and_then(leading_number));
            let round = [round[0].or(round[1]), round[1].or(round[0])];
            if size[0] > 0.0 && size[1] > 0.0 {
                let round = round.map(|radius| radius.unwrap_or(0.0));
                push_rect([side("x"), side("y")], size, round, out);
            }
        }
        "line" => out.extend([
            PathCommand::Move([side("x1"), side("y1")]),
            PathCommand::Line([side("x2"), side("y2")]),
        ]),
        "polyline" | "polygon" => {
            let mut points = Reader::new(tag.get("points").unwrap_or_default());
            while let Some(point) = points.numbers() {
                out.push(if out.is_empty() {
                    PathCommand::Move(point)
                } else {
                    PathCommand::Line(point)
                });
            }
            if tag.name == "polygon" && !out.is_empty() {
                out.push(PathCommand::Close);
            }
        }
        _ => {}
    }
}
