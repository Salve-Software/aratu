//! Gradients, whose colors and opacities have separate stops.

use aratu_vector::{Affine, Color, ColorStops, Point, Shader, Spread};

use crate::bezier::distance;
use crate::model::Gradient;

const MOST_STOPS: usize = 256;
// Between two stops where both change, color times opacity is a curve, which is cut into lines.
const PARTS_WHERE_BOTH_CHANGE: usize = 4;
const LARGEST_HIGHLIGHT: f32 = 0.99;

struct Stops<'a> {
    colors: &'a [[f32; 4]],
    opacities: &'a [[f32; 2]],
}

fn between(from: f32, to: f32, at: f32) -> f32 {
    if to > from {
        ((at - from) / (to - from)).clamp(0.0, 1.0)
    } else {
        1.0
    }
}

// Where two stops are at one place, `is_before` tells which of them counts there.
fn around<const N: usize>(
    stops: &[[f32; N]],
    (at, is_before): (f32, bool),
) -> ([f32; N], [f32; N], f32) {
    let after = stops.partition_point(|stop| stop[0] < at || (stop[0] == at && !is_before));
    let from = stops[after.saturating_sub(1)];
    let to = stops[after.min(stops.len() - 1)];
    (from, to, between(from[0], to[0], at))
}

impl Stops<'_> {
    fn opacity_at(&self, at: (f32, bool)) -> f32 {
        if self.opacities.is_empty() {
            return 1.0;
        }
        let ([_, from], [_, to], part) = around(self.opacities, at);
        (from + (to - from) * part).clamp(0.0, 1.0)
    }

    fn color_at(&self, at: (f32, bool)) -> Color {
        let ([_, from @ ..], [_, to @ ..], part) = around(self.colors, at);
        let alpha = self.opacity_at(at);
        let channel = |channel: usize| {
            let color = from[channel] + (to[channel] - from[channel]) * part;
            color.clamp(0.0, 1.0) * alpha
        };
        [channel(0), channel(1), channel(2), alpha]
    }

    fn line(&self) -> ColorStops {
        let places = self.colors.iter().map(|[at, ..]| *at);
        let mut places: Vec<f32> = places
            .chain(self.opacities.iter().map(|[at, _]| *at))
            .collect();
        places.sort_by(f32::total_cmp);
        let mut stops = Vec::with_capacity(places.len());
        for ends in places.windows(2) {
            let is_edge = ends[0] == ends[1];
            let parts = if self.opacities.is_empty() || is_edge {
                1
            } else {
                PARTS_WHERE_BOTH_CHANGE
            };
            stops.extend((0..parts).map(|part| {
                let at = ends[0] + (ends[1] - ends[0]) * part as f32 / parts as f32;
                (at, self.color_at((at, is_edge)))
            }));
        }
        let last = places.last();
        stops.extend(last.map(|last| (*last, self.color_at((*last, false)))));
        ColorStops {
            stops,
            spread: Spread::Pad,
        }
    }
}

pub(crate) fn at(gradient: &Gradient, time: f32) -> Option<aratu_vector::Gradient> {
    let numbers = gradient.stops.at(time);
    let count = gradient.colors.min(numbers.len() / 4).min(MOST_STOPS);
    let (colors, opacities) = numbers.split_at(count * 4);
    let (colors, _) = colors.as_chunks::<4>();
    let (opacities, _) = opacities.as_chunks::<2>();
    if colors.is_empty() {
        return None;
    }
    let line = Stops {
        colors,
        opacities: &opacities[..opacities.len().min(MOST_STOPS)],
    }
    .line();
    let last = line.stops.last().map_or([0.0; 4], |(_, color)| *color);
    let [from, to] = gradient.ends.each_ref().map(|end| end.value(time));
    let shader = if gradient.is_radial {
        radial([from, to], gradient, time, line)
    } else {
        Shader::linear(from, to, line)
    };
    Some(aratu_vector::Gradient {
        shader: shader.unwrap_or(Shader::Solid(last)),
        map: Affine::default(),
        of_box: false,
    })
}

fn radial([from, to]: [Point; 2], of: &Gradient, time: f32, line: ColorStops) -> Option<Shader> {
    let radius = distance(from, to);
    if radius <= 0.0 {
        return None;
    }
    let [length, angle] = of.highlight.each_ref().map(|prop| prop.value(time));
    let length = length.clamp(-LARGEST_HIGHLIGHT, LARGEST_HIGHLIGHT) * radius;
    let way = (to[1] - from[1]).atan2(to[0] - from[0]) + angle.to_radians();
    let focus = [from[0] + length * way.cos(), from[1] + length * way.sin()];
    Some(Shader::Radial {
        circles: [(focus, 0.0), (from, radius)],
        line,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::props::Prop;

    fn gradient(stops: &[f32], colors: usize, is_radial: bool) -> Gradient {
        Gradient {
            stops: Prop::Still(stops.to_vec()),
            colors,
            ends: [Prop::Still([0.0, 0.0]), Prop::Still([10.0, 0.0])],
            is_radial,
            highlight: [Prop::Still(0.0), Prop::Still(0.0)],
        }
    }

    fn color(of: &Gradient, at: Point) -> [u8; 4] {
        let shader = super::at(of, 0.0).expect("colors").shader;
        shader
            .color_at(at)
            .map(|channel| (channel * 100.0).round() as u8)
    }

    const RED_TO_BLUE: [f32; 8] = [0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0];

    #[test]
    fn colors_go_from_one_end_to_the_other_or_out_from_the_middle() {
        for is_radial in [false, true] {
            let plain = gradient(&RED_TO_BLUE, 2, is_radial);
            assert_eq!(color(&plain, [0.0, 0.0]), [100, 0, 0, 100]);
            assert_eq!(color(&plain, [5.0, 0.0]), [50, 0, 50, 100]);
            assert_eq!(color(&plain, [99.0, 0.0]), [0, 0, 100, 100]);
        }
        let out = gradient(&RED_TO_BLUE, 2, true);
        assert_eq!(color(&out, [0.0, -5.0]), [50, 0, 50, 100]);
    }

    #[test]
    fn opacities_have_places_of_their_own() {
        let stops = [&RED_TO_BLUE[..], &[0.0, 1.0, 0.5, 0.0]].concat();
        let fading = gradient(&stops, 2, false);
        assert_eq!(color(&fading, [0.0, 0.0]), [100, 0, 0, 100]);
        assert_eq!(color(&fading, [2.5, 0.0])[3], 50);
        assert_eq!(color(&fading, [5.0, 0.0]), [0; 4]);
        assert_eq!(color(&fading, [9.0, 0.0]), [0; 4]);
    }

    #[test]
    fn two_stops_at_one_place_are_a_hard_edge() {
        let stops = [0.0, 1.0, 0.0, 0.0, 0.5, 1.0, 0.0, 0.0];
        let stops = [stops, [0.5, 0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 1.0]].concat();
        let (red, blue) = ([100, 0, 0, 100], [0, 0, 100, 100]);
        let flag = gradient(&stops, 4, false);
        let colors = [1.0, 4.9, 5.1, 9.0].map(|x| color(&flag, [x, 0.0]));
        assert_eq!(colors, [red, red, blue, blue]);
        let fades = [&stops[..], &[0.0, 1.0, 0.5, 1.0, 0.5, 0.0, 1.0, 0.0]].concat();
        let half = gradient(&fades, 4, false);
        let colors = [1.0, 4.9, 5.1, 9.0].map(|x| color(&half, [x, 0.0]));
        assert_eq!(colors, [red, red, [0; 4], [0; 4]]);
    }

    #[test]
    fn a_gradient_without_a_length_is_its_last_color() {
        let mut flat = gradient(&RED_TO_BLUE, 2, false);
        flat.ends = [Prop::Still([3.0, 3.0]), Prop::Still([3.0, 3.0])];
        assert_eq!(color(&flat, [0.0, 0.0]), [0, 0, 100, 100]);
        assert!(super::at(&gradient(&[], 2, false), 0.0).is_none());
    }
}
