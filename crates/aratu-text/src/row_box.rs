//! How tall the rows of a text are, and where its letters stand in them.

use crate::lines::Lines;
use crate::paragraph::Content;
use crate::style::TextStyle;
use crate::typesetter::Typesetter;

// A height in whole pixels, turned into points and back, may be a little over what it was.
const LESS_ROUNDING_ERROR: f32 = 1.0 - 1.0 / 1_048_576.0;
const LEAST_OVERHANG: f32 = 0.5;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Reach {
    pub ascent: f32,
    pub descent: f32,
}

impl Reach {
    pub(crate) const EM_BOX: Self = Self {
        ascent: 1.0,
        descent: 0.0,
    };

    pub(crate) fn max(self, other: Self) -> Self {
        Self {
            ascent: self.ascent.max(other.ascent),
            descent: self.descent.max(other.descent),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct RowBox {
    pub height: f32,
    pub baseline: f32,
    pub snaps_to_last: bool,
    pub overhang: [u8; 2],
}

impl RowBox {
    fn new(reach: Reach, style: &TextStyle) -> Self {
        let [ascent, descent] = [reach.ascent, reach.descent].map(|side| side * style.size);
        let height = style.line_height.unwrap_or(ascent + descent);
        Self::around([ascent, descent], height, style)
    }

    fn in_whole_pixels(reach: Reach, style: &TextStyle, scale: f32) -> Self {
        let sides = [reach.ascent, reach.descent].map(|side| side * style.size);
        let pixels = style.line_height.map_or_else(
            || sides.map(|side| (side * scale).round()).iter().sum(),
            |height| (height * scale * LESS_ROUNDING_ERROR).ceil(),
        );
        Self::around(sides, pixels / scale, style)
    }

    fn around([ascent, descent]: [f32; 2], height: f32, style: &TextStyle) -> Self {
        let extra = height - ascent - descent;
        let baseline = extra * style.line_align.part_before() + ascent;
        let past = |by: f32| (by - LEAST_OVERHANG).max(0.0).ceil() as u8;
        Self {
            height,
            baseline,
            snaps_to_last: style.snaps_to_last_line,
            overhang: [past(ascent - baseline), past(baseline + descent - height)],
        }
    }

    pub(crate) fn baseline_in_pixels(&self, row: usize, rows: usize, scale: f32) -> i32 {
        let nearest_of = |row: usize| {
            let baseline = row as f32 * self.height + self.baseline;
            (baseline * scale).round() as i32
        };
        if !self.snaps_to_last {
            return nearest_of(row);
        }
        let last = rows - 1;
        let to_last = (last - row) as f32 * self.height * scale / LESS_ROUNDING_ERROR;
        nearest_of(last) - to_last.floor() as i32
    }
}

impl Typesetter {
    pub(crate) fn row_box_of(&self, reach: Reach, style: &TextStyle) -> RowBox {
        if self.fonts.platform.has_whole_pixel_rows {
            RowBox::in_whole_pixels(reach, style, self.scale)
        } else {
            RowBox::new(reach, style)
        }
    }

    pub(crate) fn row_box(&self, content: &Content, lines: &Lines) -> RowBox {
        if content.icon.is_some() {
            let line_height = None;
            let style = TextStyle {
                line_height,
                ..content.style
            };
            return self.row_box_of(Reach::EM_BOX, &style);
        }
        let of_fallbacks = if self.fonts.platform.has_whole_pixel_rows {
            lines.reach_of_fallbacks()
        } else {
            Reach::default()
        };
        if content.style_runs.is_empty()
            && of_fallbacks == Reach::default()
            && let Some(settled) = self.known.find(&content.style)
        {
            return settled.row_box;
        }
        let reach_of = |style: u16| self.styles[usize::from(style)].reach;
        let runs = content.style_runs.iter().map(|run| reach_of(run.style));
        let reach = runs.fold(reach_of(content.font_style), Reach::max);
        self.row_box_of(reach.max(of_fallbacks), &content.style)
    }
}
