//! A chart on its canvas.

use aratu_components::theme;
use aratu_ui::canvas::{Canvas, Path, Stroke, TextStyle};
use aratu_ui::{Gradient, Rect, Rgba, TextAlign, display_scale};

use crate::bars::Bars;
use crate::layout::{GAP, Layout};
use crate::look::{Kind, Look};
use crate::marks::Marks;
use crate::names::{MARK, Name, Of};
use crate::plan::Plan;
use crate::shown::Shown;
use crate::under::left_of;
use crate::words::Word;

pub(crate) const LETTERS: TextStyle = TextStyle::new(12.0).tabular_figures();
const LINE: f32 = 2.5;
const LEVEL: f32 = 1.5;
const FAINT: f32 = 1.0;
const DASHES: [f32; 2] = [4.0, 4.0];
const SHORT_DASHES: [f32; 2] = [2.5, 2.5];
const FADES_BEFORE_THE_EDGE: f32 = 12.0;

pub(crate) struct Drawing<'a> {
    look: &'a Look,
    layout: &'a Layout,
    shown: Shown<'a>,
}

impl<'a> Drawing<'a> {
    pub(crate) fn new(plan: &'a Plan, look: &'a Look, part: f64, reach: Option<[f64; 2]>) -> Self {
        let mut shown = plan.shown(part);
        shown.scales.reach = reach.unwrap_or(shown.scales.reach);
        Self {
            look,
            layout: &plan.layout,
            shown,
        }
    }

    pub(crate) fn draw(&self, canvas: &mut Canvas) {
        if self.shown.data.is_empty() {
            return self.say_that_there_is_nothing(canvas);
        }
        self.draw_values(canvas);
        self.draw_places(canvas);
        let marks = Marks {
            shown: &self.shown,
            is_smooth: self.look.is_smooth,
            width_of_a_column: 1.0 / display_scale(),
        };
        self.draw_in_sight(canvas, |canvas| {
            self.draw_as_it_comes(canvas, |canvas| self.draw_areas(canvas, &marks));
            let bars = Bars::new(&marks, self.look.kinds().collect(), self.look.is_stacked);
            for (series, color) in self.of(Kind::Bars) {
                canvas.fill(&bars.of(series), color);
            }
            self.draw_as_it_comes(canvas, |canvas| {
                for (series, color) in self.of(Kind::Line) {
                    marks.draw_line(canvas, series, LINE, color);
                }
            });
        });
        for level in &self.shown.levels {
            let dashes = Stroke::new(LEVEL).dashed(DASHES);
            self.draw_across(canvas, *level, dashes, theme::text());
        }
        for name in &self.layout.names {
            self.draw_name(canvas, *name);
        }
    }

    fn of(&self, wanted: Kind) -> impl Iterator<Item = (usize, Rgba)> {
        let kinds = self.look.kinds().enumerate();
        let of_kind = kinds.filter(move |(_, kind)| *kind == wanted);
        of_kind.map(|(series, _)| (series, self.look.color(series)))
    }

    fn say_that_there_is_nothing(&self, canvas: &mut Canvas) {
        let plot = self.shown.scales.plot;
        let middle = [plot.x + plot.w / 2.0, plot.y + plot.h / 2.0];
        let style = TextStyle::new(15.0)
            .text_align(TextAlign::Center)
            .text_align_vertical(TextAlign::Center)
            .max_width(plot.w);
        canvas.text(Word::NoData.text(), middle, style, theme::muted_text());
        let [lowest, _] = self.shown.scales.range;
        self.draw_across(canvas, lowest, Stroke::new(FAINT), theme::border());
    }

    fn draw_across(&self, canvas: &mut Canvas, value: f64, stroke: Stroke, color: Rgba) {
        let (plot, y) = (self.shown.scales.plot, self.shown.scales.y(value));
        canvas.stroke(
            &Path::line([[plot.x, y], [plot.x + plot.w, y]]),
            stroke,
            color,
        );
    }

    fn draw_values(&self, canvas: &mut Canvas) {
        let (scales, ink) = (&self.shown.scales, theme::muted_text());
        let (beside, align) = if scales.is_mirrored {
            (scales.plot.x + scales.plot.w + GAP, TextAlign::Start)
        } else {
            (scales.plot.x - GAP, TextAlign::End)
        };
        let style = LETTERS
            .text_align(align)
            .text_align_vertical(TextAlign::Center);
        for label in &self.layout.values {
            let is_ground = label.at == 0.0;
            let color = if is_ground {
                ink.with_opacity(0.6)
            } else {
                theme::border()
            };
            self.draw_across(canvas, label.at, Stroke::new(FAINT), color);
            canvas.text(&*label.text, [beside, scales.y(label.at)], style, ink);
        }
    }

    fn draw_places(&self, canvas: &mut Canvas) {
        let (scales, ink) = (&self.shown.scales, theme::muted_text());
        let y = scales.plot.y + scales.plot.h + self.layout.under;
        let [width, _] = canvas.size();
        let style = LETTERS.text_align_vertical(TextAlign::Start);
        if let Some(way) = self.layout.way_of_what_goes_on {
            let beside = scales.length_of(scales.plot.x);
            let [first, last] = scales.reach;
            for label in way.labels(self.shown.data, [first - beside, last + beside]) {
                let [own, _] = canvas.measure_text(&*label.text, style);
                let left = scales.x(label.at) - own / 2.0;
                let opacity = left.min(width - left - own) / FADES_BEFORE_THE_EDGE;
                if opacity > 0.0 {
                    let ink = ink.with_opacity(opacity.min(1.0));
                    canvas.text(label.text, [left, y], style, ink);
                }
            }
            return;
        }
        for label in &self.layout.places {
            let middle = scales.x(label.at);
            if let Some(widest) = self.layout.widest_name {
                let style = style
                    .text_align(TextAlign::Center)
                    .max_width(widest)
                    .max_lines(2);
                canvas.text(&*label.text, [middle, y], style, ink);
            } else {
                let [own, _] = canvas.measure_text(&*label.text, style);
                canvas.text(&*label.text, [left_of(middle, own, width), y], style, ink);
            }
        }
    }

    fn draw_in_sight(&self, canvas: &mut Canvas, draw: impl FnOnce(&mut Canvas)) {
        if self.layout.way_of_what_goes_on.is_none() {
            return draw(canvas);
        }
        let plot = self.shown.scales.plot;
        clip_across(canvas, [plot.x, plot.x + plot.w], draw);
    }

    fn draw_as_it_comes(&self, canvas: &mut Canvas, draw: impl FnOnce(&mut Canvas)) {
        let Some(part) = self.shown.part_that_came else {
            return draw(canvas);
        };
        let plot = self.shown.scales.plot;
        let end = plot.x + plot.w * part as f32;
        let (from, to) = if self.shown.scales.is_mirrored {
            (2.0 * plot.x + plot.w - end, plot.x + plot.w + LINE)
        } else {
            (plot.x - LINE, end)
        };
        clip_across(canvas, [from, to], draw);
    }

    fn draw_areas(&self, canvas: &mut Canvas, marks: &Marks) {
        for (series, color) in self.of(Kind::Area) {
            let area = marks.area(series);
            if self.look.is_stacked {
                canvas.fill(&area, color);
            } else {
                let fade = [color.with_opacity(0.35), color.with_opacity(0.04)];
                canvas.fill(&area, Gradient::new(fade));
                marks.draw_line(canvas, series, LINE, color);
            }
        }
    }

    fn draw_name(&self, canvas: &mut Canvas, name: Name) {
        let (align, way) = if self.shown.scales.is_mirrored {
            (TextAlign::End, -1.0)
        } else {
            (TextAlign::Start, 1.0)
        };
        let mut x = name.x;
        if name.has_mark {
            self.draw_mark(canvas, name, x.min(x + way * MARK));
            x += way * (MARK + GAP);
        }
        let style = LETTERS
            .text_align(align)
            .text_align_vertical(TextAlign::Center);
        let words = self.look.name(name.of);
        canvas.text(words, [x, name.middle], style, theme::text());
    }

    fn draw_mark(&self, canvas: &mut Canvas, name: Name, left: f32) {
        let (from, to) = (left + LINE / 2.0, left + MARK - LINE / 2.0);
        let line = Path::line([[from, name.middle], [to, name.middle]]);
        match name.of {
            Of::Level(_) => {
                let dashes = Stroke::new(LEVEL).dashed(SHORT_DASHES);
                canvas.stroke(&line, dashes, theme::text());
            }
            Of::Series(at) if self.look.series[at].kind == Kind::Line => {
                canvas.stroke(&line, Stroke::new(LINE).rounded(), self.look.color(at));
            }
            Of::Series(at) => {
                let square = Rect::new(left, name.middle - MARK / 2.0, MARK, MARK);
                canvas.fill(&Path::rounded_rect(square, 3.0), self.look.color(at));
            }
        }
    }
}

// A clip at whole pixels needs no layer.
fn clip_across(canvas: &mut Canvas, sides: [f32; 2], draw: impl FnOnce(&mut Canvas)) {
    let (scale, [_, height]) = (display_scale(), canvas.size());
    let [from, to] = sides.map(|side| (side * scale).round() / scale);
    let seen = Rect::new(from, 0.0, to - from, (height * scale).round() / scale);
    canvas.clip(&Path::rect(seen), draw);
}
