//! Caret positions, hit testing and highlights.

use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;

use super::placement::RowAlignment;
use super::{Lines, Row};
use crate::Position;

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
    fn clusters(&self, row: &Row, across: RowAlignment) -> Vec<Cluster> {
        let mut x = self.row_left(row, across);
        if row.rtl && row.ellipsis {
            let ellipsis = self.ellipsis.iter().map(|glyph| self.size * glyph.advance);
            x += ellipsis.sum::<f32>();
        }
        let mut clusters: Vec<Cluster> = Vec::new();
        for run in self.direction_runs(row) {
            let rtl = run.is_rtl();
            let first = clusters.len();
            let (mut byte, mut width) = (run.byte, 0.0);
            for glyph in &self.glyphs[run.glyphs] {
                width += self.size * glyph.advance;
                if glyph.bytes > 0 {
                    let bytes = byte..byte + usize::from(glyph.bytes);
                    byte = bytes.end;
                    clusters.push(Cluster {
                        bytes,
                        left: 0.0,
                        width,
                        rtl,
                    });
                    width = 0.0;
                }
            }
            if rtl {
                clusters[first..].reverse();
            }
            for cluster in &mut clusters[first..] {
                cluster.left = x;
                x += cluster.width;
            }
        }
        clusters
    }

    pub(crate) fn caret(&self, text: &str, at: Position, across: RowAlignment) -> (usize, f32) {
        let row = self.row_at(at);
        let shown = &self.rows[row];
        if !self.level_runs.is_empty() {
            let caret = caret_in_clusters(&self.clusters(shown, across), text, at);
            return (row, caret.unwrap_or_else(|| self.row_left(shown, across)));
        }
        let mut x = self.row_left(shown, across);
        let mut byte = shown.start as usize;
        for glyph in &self.glyphs[shown.glyphs.clone()] {
            if at.byte <= byte {
                break;
            }
            let next = byte + usize::from(glyph.bytes);
            x += self.size * glyph.advance * fraction_before(&text[byte..next], at.byte - byte);
            byte = next;
        }
        (row, x)
    }

    pub(crate) fn position_at(
        &self,
        text: &str,
        row: usize,
        x: f32,
        across: RowAlignment,
    ) -> Position {
        let row = row.min(self.rows.len() - 1);
        let shown = &self.rows[row];
        let next = self.rows.get(row + 1).map(|next| next.start as usize);
        if !self.level_runs.is_empty() {
            let place = position_in_clusters(&self.clusters(shown, across), text, x, next);
            return place.unwrap_or_else(|| (shown.start as usize).into());
        }
        let mut x = x - self.row_left(shown, across);
        let mut byte = shown.start as usize;
        let mut wide = 0.0;
        for glyph in &self.glyphs[shown.glyphs.clone()] {
            wide += self.size * glyph.advance;
            if glyph.bytes == 0 {
                continue;
            }
            let next = byte + usize::from(glyph.bytes);
            if x < wide {
                byte += bytes_before(&text[byte..next], x / wide);
                break;
            }
            x -= wide;
            (wide, byte) = (0.0, next);
        }
        Position {
            byte,
            upstream: next == Some(byte),
        }
    }

    pub(crate) fn highlight(
        &self,
        text: &str,
        range: Range<usize>,
        across: RowAlignment,
        mut each: impl FnMut(usize, f32, f32),
    ) {
        if range.is_empty() {
            return;
        }
        let first = self.row_at(range.start.into());
        for row in first..self.rows.len() {
            let shown = &self.rows[row];
            if shown.start as usize >= range.end && row > first {
                break;
            }
            let next = self.rows.get(row + 1).map(|next| next.start as usize);
            let goes_on = next.is_some_and(|next| range.end >= next);
            let edge = || across.width.unwrap_or_else(|| self.width());
            if !self.level_runs.is_empty() {
                let clusters = self.clusters(shown, across);
                let taken = covered_ranges(&clusters, text, &range);
                let end = shown.width + self.row_left(shown, across);
                let past = match (goes_on, shown.rtl) {
                    (false, _) => None,
                    (true, true) => Some([0.0, self.row_left(shown, across)]),
                    (true, false) => Some([end, edge().max(end)]),
                };
                for [from, to] in join_adjacent(taken, past) {
                    each(row, from, to);
                }
                continue;
            }
            let from = match row == first {
                true => self.caret(text, range.start.into(), across).1,
                false => self.row_left(shown, across),
            };
            let to = match goes_on {
                true => edge().max(from),
                false => self.caret(text, range.end.into(), across).1,
            };
            each(row, from, to);
        }
    }

    fn row_at(&self, at: Position) -> usize {
        let after = self
            .rows
            .partition_point(|row| row.start as usize <= at.byte);
        let row = after.saturating_sub(1);
        let broke_here = || {
            let before = &self.rows[row - 1];
            let bytes = self.glyphs[before.glyphs.clone()].iter();
            let length: usize = bytes.map(|glyph| usize::from(glyph.bytes)).sum();
            before.start as usize + length == at.byte
        };
        let starts_here = self.rows[row].start as usize == at.byte;
        match at.upstream && row > 0 && starts_here && broke_here() {
            true => row - 1,
            false => row,
        }
    }
}

fn caret_in_clusters(clusters: &[Cluster], text: &str, at: Position) -> Option<f32> {
    let ends_here = |cluster: &&Cluster| cluster.bytes.end == at.byte;
    let before = clusters.iter().find(ends_here);
    let after = (clusters.iter()).find(|cluster| cluster.bytes.contains(&at.byte));
    let beside = match at.upstream {
        true => before.or(after),
        false => after.or(before),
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
    match whole {
        true => 1.0,
        false => {
            let before = letters().filter(|(at, letter)| at + letter.len() <= byte);
            before.count() as f32 / letters().count() as f32
        }
    }
}

fn bytes_before(cluster: &str, part: f32) -> usize {
    let letters = cluster.graphemes(true).count();
    let before = (part.max(0.0) * letters as f32).round() as usize;
    cluster.graphemes(true).take(before).map(str::len).sum()
}
