//! Cuts a line into dashes.

use std::mem;

use super::{Segment, Stroke, Stroker, direction};
use crate::raster::{flatten_cubic, flatten_quad};
use crate::{PathCommand, Point};

const MAX_DASHES: usize = 1 << 16;
const PARTS_OF_A_CURVE: f32 = 32.0;

struct DashPattern<'a> {
    lengths: &'a [f32],
    index: usize,
    left: f32,
}

impl<'a> DashPattern<'a> {
    fn new(stroke: &'a Stroke) -> Self {
        let lengths = &stroke.dashes[..];
        let sum: f32 = lengths.iter().sum();
        let period = if lengths.len().is_multiple_of(2) {
            sum
        } else {
            2.0 * sum
        };
        let mut pattern = Self {
            lengths,
            index: 0,
            left: lengths[0],
        };
        let mut skipped = stroke.dash_offset.rem_euclid(period);
        while skipped > 0.0 && pattern.left <= skipped {
            skipped -= pattern.left;
            pattern.advance();
        }
        pattern.left -= skipped;
        pattern
    }

    fn is_on(&self) -> bool {
        self.index.is_multiple_of(2)
    }

    fn advance(&mut self) {
        self.index += 1;
        self.left = self.lengths[self.index % self.lengths.len()];
    }

    fn next_change(&mut self, room: f64) -> Option<f64> {
        let after = f64::from(self.left);
        if after < room {
            self.advance();
            Some(after)
        } else {
            self.left = (after - room) as f32;
            None
        }
    }
}

#[derive(Clone, Copy)]
struct Cut {
    at: Point,
    way: Point,
    part: f32,
}

impl Segment {
    fn length(&self) -> f64 {
        let [across, down] = [0, 1].map(|side| self.to[side] - self.from[side]);
        f64::from(across.hypot(down))
    }

    fn cut_at(&self, part: f32) -> Cut {
        let mix = |[one, other]: [Point; 2]| {
            [0, 1].map(|side| one[side] + (other[side] - one[side]) * part)
        };
        let way = mix(self.ways);
        Cut {
            at: mix([self.from, self.to]),
            way: direction([0.0; 2], way).unwrap_or(way),
            part,
        }
    }

    fn between(&self, from: Cut, to: Cut) -> Option<Self> {
        (from.part < to.part).then_some(Self {
            from: from.at,
            to: to.at,
            ways: [from.way, to.way],
            ends_at_corner: self.ends_at_corner,
        })
    }
}

impl Stroke {
    pub(crate) fn dash_count(&self, steps: &[PathCommand]) -> usize {
        let period: f32 = self.dashes.iter().sum();
        if period.is_nan() || period <= 0.0 {
            return 0;
        }
        let periods = (path_length(steps) / period).ceil().max(1.0);
        let count = (periods as usize).saturating_mul(self.dashes.len());
        if count > MAX_DASHES { 0 } else { count }
    }

    pub(crate) fn scale_dashes(&mut self, steps: &[PathCommand], path_length_given: f32) {
        let by = path_length(steps) / path_length_given;
        self.dash_offset *= by;
        for length in &mut self.dashes {
            *length *= by;
        }
    }
}

fn path_length(steps: &[PathCommand]) -> f32 {
    let mut length = 0.0;
    let mut start = [0.0; 2];
    let mut at = start;
    for step in steps {
        let from = at;
        let mut line = |to: Point| {
            length += (to[0] - at[0]).hypot(to[1] - at[1]);
            at = to;
        };
        match *step {
            PathCommand::Move(to) => {
                start = to;
                at = to;
            }
            PathCommand::Line(to) => line(to),
            PathCommand::Quad([control, to]) => {
                flatten_quad(
                    from,
                    control,
                    to,
                    f32::INFINITY,
                    PARTS_OF_A_CURVE,
                    |at, _| line(at),
                );
            }
            PathCommand::Cubic([one, other, to]) => {
                let controls = [one, other];
                flatten_cubic(
                    from,
                    controls,
                    to,
                    f32::INFINITY,
                    PARTS_OF_A_CURVE,
                    |at, _| line(at),
                );
            }
            PathCommand::Close => line(start),
        }
    }
    length
}

impl<F: FnMut(PathCommand)> Stroker<'_, F> {
    pub(super) fn dashed_line(&mut self, segments: &[Segment], closed: bool) {
        let mut pattern = DashPattern::new(self.stroke);
        let holds_first = closed && pattern.is_on();
        let mut first = None;
        let mut dash = Vec::new();
        for segment in segments {
            let mut from = segment.cut_at(0.0);
            let length = segment.length();
            let mut along = 0.0;
            while let Some(after) = pattern.next_change(length - along) {
                along += after;
                let to = segment.cut_at((along / length) as f32);
                if !pattern.is_on() {
                    dash.extend(segment.between(from, to));
                    if holds_first && first.is_none() {
                        first = Some((mem::take(&mut dash), to));
                    } else {
                        self.dash(&dash, to);
                        dash.clear();
                    }
                }
                from = to;
            }
            if pattern.is_on() {
                dash.extend(segment.between(from, segment.cut_at(1.0)));
            }
        }
        match first {
            None if holds_first => self.line(segments, true),
            None => self.line(&dash, false),
            Some((first, end)) if dash.is_empty() => self.dash(&first, end),
            Some((first, _)) => {
                dash.extend(first);
                self.line(&dash, false);
            }
        }
    }

    fn dash(&mut self, segments: &[Segment], end: Cut) {
        if segments.is_empty() {
            self.caps(end.at, end.way);
        } else {
            self.line(segments, false);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Affine, Cap, Rasterizer, parse_path, stroke_path};

    fn dashed(dashes: &[f32], dash_offset: f32, cap: Cap) -> Stroke {
        Stroke {
            cap,
            dashes: dashes.to_vec(),
            dash_offset,
            ..Stroke::default()
        }
    }

    fn outline(data: &str, stroke: &Stroke) -> Rasterizer {
        let mut steps = Vec::new();
        parse_path(data, &mut steps);
        let mut rasterizer = Rasterizer::default();
        rasterizer.begin(Affine::default());
        stroke_path(&steps, stroke, 0.01, &mut |step| rasterizer.push(step));
        rasterizer
    }

    fn picture(data: &str, stroke: &Stroke) -> Vec<String> {
        let mut rasterizer = outline(data, stroke);
        let Some(mask) = rasterizer.mask(4096) else {
            return Vec::new();
        };
        let before = " ".repeat(mask.left as usize);
        let letter = |texel: &u8| match texel {
            255 => '#',
            64.. => '+',
            _ => ' ',
        };
        let rows = mask.texels.chunks_exact(mask.width as usize);
        let rows = rows.map(|row| row.iter().map(letter).collect::<String>());
        rows.map(|row| (before.clone() + &row).trim_end().to_owned())
            .collect()
    }

    #[test]
    fn a_line_is_drawn_and_skipped_as_the_lengths_say() {
        for (dashes, offset, drawn) in [
            (&[3.0, 1.0][..], 0.0, "### ### ### #"),
            (&[2.0], 0.0, "##  ##  ##  #"),
            (&[1.0, 2.0, 3.0], 0.0, "#  ### ##   #"),
            (&[3.0, 1.0], 2.0, "# ### ### ###"),
            (&[3.0, 1.0], -1.0, " ### ### ###"),
            (&[3.0, 1.0], 403.0, " ### ### ###"),
            (&[90.0, 1.0], 0.0, "#############"),
            (&[4.0, 0.0], 0.0, "#############"),
        ] {
            let row = picture("M0 .5h13", &dashed(dashes, offset, Cap::Butt));
            assert_eq!(row, [drawn], "{dashes:?} from {offset}");
        }
    }

    #[test]
    fn a_dash_goes_around_a_corner() {
        let corner = picture("M0 .5h3.5v9", &dashed(&[5.0, 99.0], 0.0, Cap::Butt));
        assert_eq!(corner, ["####", "   #"]);
    }

    #[test]
    fn the_last_dash_of_a_closed_line_joins_the_first() {
        let wide = |dashes| Stroke {
            width: 2.0,
            ..dashed(dashes, 0.0, Cap::Butt)
        };
        let ends = wide(&[2.0, 28.0, 2.0]);
        assert_eq!(picture("M1 1h8v8h-8z", &ends), ["###", "###", "##"]);
        assert_eq!(picture("M1 1h8v8h-8v-8", &ends), [" ##", "###", "##"]);
        let longer = wide(&[33.0, 1.0]);
        assert_eq!(picture("M1 1h8v8h-8z", &longer)[0], "##########");
    }

    #[test]
    fn a_dash_of_no_length_is_a_dot_if_the_line_has_ends() {
        let line = "M.5 .5h9";
        let dots = |cap| picture(line, &dashed(&[0.0, 3.0], 0.0, cap));
        assert_eq!(dots(Cap::Round), ["+  +  +"], "and none at the very end");
        assert_eq!(dots(Cap::Square), ["#  #  #"]);
        assert_eq!(dots(Cap::Butt), [""; 0]);
        let around = dashed(&[0.0, 2.0], 0.0, Cap::Square);
        assert_eq!(picture("M.5 .5h2v2h-2z", &around), ["# #", "", "# #"]);
        let slanted = outline("M5 5l9 9", &dashed(&[0.0, 99.0], 0.0, Cap::Square));
        let [low, high] = slanted.bounds().expect("a dot");
        let side = high[0] - low[0];
        assert!((side - 2.0_f32.sqrt()).abs() < 1e-3, "turned: {side}");
    }

    #[test]
    fn lengths_are_scaled_to_the_length_that_a_path_is_said_to_have() {
        let mut quarters = dashed(&[1.0, 3.0], 1.0, Cap::Butt);
        let steps = [[0.0, 0.0], [8.0, 0.0], [8.0, 8.0]].map(PathCommand::Line);
        quarters.scale_dashes(&steps, 4.0);
        assert_eq!(
            (&quarters.dashes[..], quarters.dash_offset),
            (&[4.0, 12.0][..], 4.0)
        );

        let mut circle = Vec::new();
        parse_path("M10 0A10 10 0 0 1-10 0A10 10 0 0 1 10 0M50 50", &mut circle);
        let around = path_length(&circle) / (20.0 * std::f32::consts::PI);
        assert!((around - 1.0).abs() < 1e-3, "{around}");
    }

    #[test]
    fn dashes_too_small_to_tell_apart_are_a_solid_line() {
        for dashes in [&[1e-9][..], &[0.0, 0.0], &[f32::NAN], &[f32::INFINITY, 1.0]] {
            let line = picture("M0 .5h5", &dashed(dashes, 0.0, Cap::Butt));
            assert_eq!(line, ["#####"], "{dashes:?}");
        }
    }
}
