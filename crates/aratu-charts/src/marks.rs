//! The lines and the areas, in points of the canvas.

use std::ops::Range;

use aratu_ui::Rgba;
use aratu_ui::canvas::{Canvas, Path, Stroke};

use crate::shown::Shown;
use crate::thin::{Extent, drawn_through, extents};

type Point = [f32; 2];

const BETWEEN_AREAS: f32 = 1.5;
const MOST_ON_A_SPOT: f32 = 8.0;

#[derive(Clone, Copy)]
enum End {
    From,
    Top,
}

pub(crate) struct Marks<'a> {
    pub(crate) shown: &'a Shown<'a>,
    pub(crate) is_smooth: bool,
    pub(crate) width_of_a_column: f32,
}

impl Marks<'_> {
    fn point(&self, series: usize, row: usize, end: End) -> Point {
        let Shown { data, scales, .. } = self.shown;
        let value = self.shown.span(series, row)[end as usize];
        [scales.x(data.at[row]), scales.y(value)]
    }

    fn extents_of_many(&self, series: usize, rows: &Range<usize>, end: End) -> Option<Vec<Extent>> {
        let Shown { data, scales, .. } = self.shown;
        let [from, to] = [rows.start, rows.end - 1].map(|row| scales.x(data.at[row]));
        let columns = (to - from).abs() / self.width_of_a_column;
        let points = rows.clone().map(|row| self.point(series, row, end));
        let is_long = rows.len() as f32 > columns.max(MOST_ON_A_SPOT);
        is_long.then(|| extents(points, self.width_of_a_column))
    }

    fn edge(&self, series: usize, rows: &Range<usize>, end: End) -> Vec<Point> {
        let Some(extents) = self.extents_of_many(series, rows, end) else {
            let points = rows.clone().map(|row| self.point(series, row, end));
            return points.collect();
        };
        let middle = |extent: &Extent| [extent.x, f32::midpoint(extent.top, extent.bottom)];
        extents.iter().map(middle).collect()
    }

    // With one more on each side, to which a line goes.
    pub(crate) fn rows_in_sight(&self) -> Range<usize> {
        let Shown { data, scales, .. } = self.shown;
        let ([first, last], half) = (scales.reach, data.band.unwrap_or(0.0) / 2.0);
        let begin = data.at.partition_point(|at| *at < first - half);
        let end = data.at.partition_point(|at| *at <= last + half);
        begin.saturating_sub(1)..(end + 1).min(data.len())
    }

    fn runs_between_gaps(&self, series: usize) -> Vec<Range<usize>> {
        let values = &self.shown.data.series[series];
        let mut runs: Vec<Range<usize>> = Vec::new();
        for row in self.rows_in_sight() {
            if values.own(row).is_nan() {
                continue;
            }
            match runs.last_mut() {
                Some(run) if run.end == row => run.end += 1,
                _ => runs.push(row..row + 1),
            }
        }
        runs
    }

    fn go_through(&self, path: &mut Path, points: impl IntoIterator<Item = Point>) {
        if self.is_smooth {
            path.curve_to(points);
        } else {
            for point in points {
                path.line_to(point);
            }
        }
    }

    // A value between two gaps is a dot, as the ends of a line are round.
    pub(crate) fn draw_line(&self, canvas: &mut Canvas, series: usize, pen: f32, color: Rgba) {
        let (mut line, mut outline) = (Path::new(), Path::new());
        for run in self.runs_between_gaps(series) {
            if let Some(extents) = self.extents_of_many(series, &run, End::Top) {
                let around = drawn_through(&extents, self.width_of_a_column, pen);
                outline.move_to(around[0]);
                for point in around {
                    outline.line_to(point);
                }
                outline.close();
            } else {
                let points = self.edge(series, &run, End::Top);
                line.move_to(points[0]).line_to(points[0]);
                self.go_through(&mut line, points);
            }
        }
        canvas.stroke(&line, Stroke::new(pen).rounded(), color);
        canvas.fill(&outline, color);
    }

    pub(crate) fn draw_dot_at_the_last(&self, canvas: &mut Canvas, radius: f32, color: Rgba) {
        let data = self.shown.data;
        if let Some(last) = (0..data.len()).rfind(|row| data.is_known(*row)) {
            canvas.fill(&Path::circle(self.point(0, last, End::Top), radius), color);
        }
    }

    pub(crate) fn area(&self, series: usize) -> Path {
        let is_on_others = self.shown.data.series[series].is_on_others();
        let ground = self.shown.scales.y(self.shown.scales.ground());
        let mut path = Path::new();
        for run in self.runs_between_gaps(series) {
            let top = self.edge(series, &run, End::Top);
            let ends = [top[top.len() - 1], top[0]].map(|[x, _]| [x, ground]);
            path.move_to(top[0]);
            self.go_through(&mut path, top);
            if is_on_others {
                let under = self.edge(series, &run, End::From).into_iter().rev();
                let gap = |y: f32| if y < ground { BETWEEN_AREAS } else { 0.0 };
                self.go_through(&mut path, under.map(|[x, y]| [x, y - gap(y)]));
            } else {
                path.line_to(ends[0]).line_to(ends[1]);
            }
            path.close();
        }
        path
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use aratu_ui::Rect;

    use super::*;
    use crate::data::Data;
    use crate::look::Kind;
    use crate::scales::Scales;
    use crate::value::Spot;

    pub(crate) fn data(series: Vec<Vec<f64>>, kind: Kind) -> Data {
        let spots = (0..series[0].len()).map(|at| Spot::Number(at as f64));
        let kinds = vec![kind; series.len()];
        Data::new(spots.collect(), series, &kinds, false)
    }

    pub(crate) fn scales(data: &Data, high: f64) -> Scales {
        Scales {
            plot: Rect::new(0.0, 0.0, 100.0, 100.0),
            reach: data.reach(),
            range: [0.0, high],
            is_mirrored: false,
        }
    }

    pub(crate) fn marks<'a>(shown: &'a Shown<'a>) -> Marks<'a> {
        Marks {
            shown,
            is_smooth: false,
            width_of_a_column: 0.5,
        }
    }

    #[test]
    fn a_gap_in_the_data_is_a_gap_in_the_line() {
        let data = data(vec![vec![1.0, 2.0, f64::NAN, 4.0, f64::NAN]], Kind::Line);
        let shown = Shown::at_rest(&data, scales(&data, 4.0));
        assert_eq!(marks(&shown).runs_between_gaps(0), [0..2, 3..4]);
    }

    #[test]
    fn only_what_is_seen_is_followed() {
        let data = data(vec![(0..1_000).map(f64::from).collect()], Kind::Line);
        let shown = Shown::at_rest(
            &data,
            Scales {
                reach: [100.0, 110.0],
                ..scales(&data, 1_000.0)
            },
        );
        assert_eq!(marks(&shown).rows_in_sight(), 99..112);
    }

    #[test]
    fn an_area_is_closed_at_the_ground() {
        let data = data(vec![vec![4.0, 2.0]], Kind::Area);
        let shown = Shown::at_rest(&data, scales(&data, 4.0));
        let mut area = Path::line([[0.0, 0.0], [0.0, 0.0], [100.0, 50.0], [100.0, 100.0]]);
        area.line_to([0.0, 100.0]).close();
        assert_eq!(marks(&shown).area(0), area);
    }
}
