//! Caret positions, hit testing and highlights.

use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;

use super::Lines;
use super::placement::RowAlignment;
use super::shaped_row::{self, ShapedRow};
use crate::Position;
use crate::words::Shaper;

#[derive(Clone, Debug, PartialEq)]
struct Cluster {
    bytes: Range<usize>,
    left: f32,
    width: f32,
    rtl: bool,
}

impl Cluster {
    fn caret_x(&self, text: &str, byte: usize) -> f32 {
        let part = fraction_before(&text[self.bytes.clone()], byte - self.bytes.start);
        self.left + self.width * if self.rtl { 1.0 - part } else { part }
    }
}

fn covered_ranges(clusters: &[Cluster], text: &str, range: &Range<usize>) -> Vec<[f32; 2]> {
    let within =
        |cluster: &&Cluster| cluster.bytes.start < range.end && range.start < cluster.bytes.end;
    let part = |cluster: &Cluster| {
        let ends = [
            range.start.max(cluster.bytes.start),
            range.end.min(cluster.bytes.end),
        ];
        let [one, other] = ends.map(|byte| cluster.caret_x(text, byte));
        [one.min(other), one.max(other)]
    };
    clusters.iter().filter(within).map(part).collect()
}

impl Lines {
    fn clusters(&self, shaped: &ShapedRow) -> Vec<Cluster> {
        let mut x = shaped.left;
        let mut clusters: Vec<Cluster> = Vec::with_capacity(shaped.glyphs.len());
        for run in &shaped.runs {
            if run.is_ellipsis {
                x += self.ellipsis_width;
                continue;
            }
            let first = clusters.len();
            let mut byte = run.byte;
            for (length, advance) in shaped_row::clusters(&shaped.glyphs[run.glyphs.clone()]) {
                let bytes = byte..byte + length;
                byte = bytes.end;
                clusters.push(Cluster {
                    bytes,
                    left: 0.0,
                    width: self.size * advance,
                    rtl: run.is_rtl(),
                });
            }
            if run.is_rtl() {
                clusters[first..].reverse();
            }
            for cluster in &mut clusters[first..] {
                cluster.left = x;
                x += cluster.width;
            }
        }
        clusters
    }

    pub(crate) fn caret(
        &self,
        row: usize,
        at: Position,
        across: RowAlignment,
        shaper: &mut Shaper,
        shaped: &mut ShapedRow,
    ) -> f32 {
        let row = &self.rows[row];
        self.shape_row(row, across, shaper, shaped);
        let clusters = self.clusters(shaped);
        let caret = caret_in_clusters(&clusters, shaper.text, at);
        caret.unwrap_or(shaped.left)
    }

    pub(crate) fn position_at(
        &self,
        row: usize,
        x: f32,
        across: RowAlignment,
        shaper: &mut Shaper,
        shaped: &mut ShapedRow,
    ) -> Position {
        let index = row.min(self.rows.len() - 1);
        let row = &self.rows[index];
        let next = self.rows.get(index + 1).map(|next| next.start as usize);
        self.shape_row(row, across, shaper, shaped);
        let clusters = self.clusters(shaped);
        let position = position_in_clusters(&clusters, shaper.text, x, next);
        position.unwrap_or_else(|| (row.start as usize).into())
    }

    pub(crate) fn rows_over(&self, range: &Range<usize>) -> Range<usize> {
        if range.is_empty() {
            return 0..0;
        }
        let first = self.row_at(range.start.into());
        let after = (self.rows).partition_point(|row| (row.start as usize) < range.end);
        first..after.max(first + 1)
    }

    // From side to side of a row that is covered up to the next one, for which no letter is shaped.
    pub(crate) fn whole_row(
        &self,
        index: usize,
        range: &Range<usize>,
        across: RowAlignment,
        edge: f32,
    ) -> Option<[f32; 2]> {
        let (row, next) = (&self.rows[index], self.rows.get(index + 1)?);
        let is_whole = range.start <= row.start as usize && range.end >= next.start as usize;
        let starts_at_its_left = self.level_runs.is_empty() && !self.justifies;
        (is_whole && starts_at_its_left).then(|| {
            let left = self.row_left(row.width, row.rtl, across);
            [left, edge.max(left)]
        })
    }

    pub(crate) fn highlight_row(
        &self,
        index: usize,
        range: &Range<usize>,
        (across, edge): (RowAlignment, f32),
        shaper: &mut Shaper,
        shaped: &mut ShapedRow,
    ) -> Vec<[f32; 2]> {
        let row = &self.rows[index];
        let next = self.rows.get(index + 1).map(|next| next.start as usize);
        let goes_on = next.is_some_and(|next| range.end >= next);
        let starts_before = range.start <= row.start as usize;
        let runs_one_way = self.level_runs.is_empty();
        self.shape_row(row, across, shaper, shaped);
        let clusters = self.clusters(shaped);
        let left = shaped.left;
        if runs_one_way {
            let x_at = |byte: usize| {
                let caret = caret_in_clusters(&clusters, shaper.text, byte.into());
                caret.unwrap_or(left)
            };
            let from = if starts_before {
                left
            } else {
                x_at(range.start)
            };
            let to = if goes_on { edge } else { x_at(range.end) };
            return vec![[from, to.max(from)]];
        }
        let taken = covered_ranges(&clusters, shaper.text, range);
        let end = left + shaped.width;
        let past = match (goes_on, row.rtl) {
            (false, _) => None,
            (true, true) => Some([0.0, left]),
            (true, false) => Some([end, edge.max(end)]),
        };
        join_adjacent(taken, past)
    }

    pub(crate) fn runs_from_right_at(&self, at: Position) -> bool {
        self.has_rtl() && self.rows[self.row_at(at)].rtl
    }

    pub(crate) fn row_at(&self, at: Position) -> usize {
        let after = (self.rows).partition_point(|row| row.start as usize <= at.byte);
        let row = after.saturating_sub(1);
        let starts_here = self.rows[row].start as usize == at.byte;
        let is_at_break = row > 0 && starts_here && self.rows[row - 1].end as usize == at.byte;
        if at.upstream && is_at_break {
            row - 1
        } else {
            row
        }
    }
}

fn caret_in_clusters(clusters: &[Cluster], text: &str, at: Position) -> Option<f32> {
    let ends_here = |cluster: &&Cluster| cluster.bytes.end == at.byte;
    let before = clusters.iter().find(ends_here);
    let after = (clusters.iter()).find(|cluster| cluster.bytes.contains(&at.byte));
    let beside = if at.upstream {
        before.or(after)
    } else {
        after.or(before)
    };
    let last = || clusters.iter().max_by_key(|cluster| cluster.bytes.end);
    let beside = beside.or_else(last)?;
    Some(beside.caret_x(text, at.byte.min(beside.bytes.end)))
}

fn position_in_clusters(
    clusters: &[Cluster],
    text: &str,
    x: f32,
    next: Option<usize>,
) -> Option<Position> {
    let past = |cluster: &&Cluster| x < cluster.left + cluster.width;
    let under = clusters.iter().find(past).or(clusters.last())?;
    let part = (x - under.left) / under.width.max(f32::MIN_POSITIVE);
    let part = if under.rtl { 1.0 - part } else { part };
    let byte = under.bytes.start + bytes_before(&text[under.bytes.clone()], part.min(1.0));
    let after = (clusters.iter()).find(|cluster| cluster.bytes.contains(&byte));
    let is_elsewhere = match after {
        Some(after) => (after.caret_x(text, byte) - under.caret_x(text, byte)).abs() > 0.01,
        None => next == Some(byte),
    };
    Some(Position {
        byte,
        upstream: byte == under.bytes.end && is_elsewhere,
    })
}

fn join_adjacent(parts: Vec<[f32; 2]>, past: Option<[f32; 2]>) -> Vec<[f32; 2]> {
    let (before, after) = match past {
        Some(past) if past[0] == 0.0 => (Some(past), None),
        past => (None, past),
    };
    let mut joined: Vec<[f32; 2]> = Vec::new();
    for part in before.into_iter().chain(parts).chain(after) {
        match joined.last_mut() {
            Some(last) if (part[0] - last[1]).abs() < 0.01 => last[1] = part[1],
            _ => joined.push(part),
        }
    }
    joined
}

fn fraction_before(cluster: &str, byte: usize) -> f32 {
    let whole = byte >= cluster.len();
    let letters = || cluster.grapheme_indices(true);
    if whole {
        1.0
    } else {
        let before = letters().filter(|(at, letter)| at + letter.len() <= byte);
        before.count() as f32 / letters().count() as f32
    }
}

fn bytes_before(cluster: &str, part: f32) -> usize {
    let letters = cluster.graphemes(true).count();
    let before = (part.max(0.0) * letters as f32).round() as usize;
    cluster.graphemes(true).take(before).map(str::len).sum()
}
