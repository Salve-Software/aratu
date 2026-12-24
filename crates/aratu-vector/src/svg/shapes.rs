//! The paths of the basic shapes.

use super::tags::Tag;
use super::values::{diagonal, parse_length};
use crate::numbers::Reader;
use crate::path::{push_ellipse, push_rect};
use crate::{PathCommand, Point, parse_path};

pub(super) fn read_shape(tag: &Tag, viewport: Point, out: &mut Vec<PathCommand>) {
    let [across, down] = viewport;
    let given = |name: &str, whole: f32| tag.get(name).and_then(|value| parse_length(value, whole));
    let side = |name: &str, whole: f32| given(name, whole).unwrap_or(0.0);
    let point = |[x, y]: [&str; 2]| [side(x, across), side(y, down)];
    match tag.name {
        "path" => parse_path(tag.get("d").unwrap_or_default(), out),
        "circle" | "ellipse" => {
            let radii = match tag.name {
                "circle" => [side("r", diagonal(viewport)); 2],
                _ => point(["rx", "ry"]),
            };
            if radii[0] > 0.0 && radii[1] > 0.0 {
                push_ellipse(point(["cx", "cy"]), radii, out);
            }
        }
        "rect" => {
            let size = point(["width", "height"]);
            let round = [given("rx", across), given("ry", down)];
            let round = [round[0].or(round[1]), round[1].or(round[0])];
            if size[0] > 0.0 && size[1] > 0.0 {
                let round = round.map(|radius| radius.unwrap_or(0.0));
                push_rect(point(["x", "y"]), size, round, out);
            }
        }
        "line" => out.extend([
            PathCommand::Move(point(["x1", "y1"])),
            PathCommand::Line(point(["x2", "y2"])),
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
