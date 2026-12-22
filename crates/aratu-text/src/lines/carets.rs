//! Where a caret stands, what is nearest to a point, and what a highlight covers.

use std::ops::Range;

use unicode_segmentation::UnicodeSegmentation;

use super::placing::Across;
use super::{Lines, Row};
use crate::Position;

/// Letters drawn as one: their bytes, from where across the row, how wide, and which way they run.
#[derive(Clone, Debug, PartialEq)]
struct Cluster {
    bytes: Range<usize>,
    left: f32,
    width: f32,
    rtl: bool,
}

impl Cluster {
    /// Where across the row a caret before a byte of it is.
    fn caret(&self, text: &str, byte: usize) -> f32 {
        let part = share(&text[self.bytes.clone()], byte - self.bytes.start);
        self.left + self.width * if self.rtl { 1.0 - part } else { part }
    }
}

/// From where to where across a row the letters of a range are.
fn taken(clusters: &[Cluster], text: &str, range: &Range<usize>) -> Vec<[f32; 2]> {
    let within =
        |cluster: &&Cluster| cluster.bytes.start < range.end && range.start < cluster.bytes.end;
    let part = |cluster: &Cluster| {
        let ends = [
            range.start.max(cluster.bytes.start),
            range.end.min(cluster.bytes.end),
        ];
        let [one, other] = ends.map(|byte| cluster.caret(text, byte));
        [one.min(other), one.max(other)]
    };
    clusters.iter().filter(within).map(part).collect()
}

impl Lines {
    /// The clusters of a row, from the left to the right of it.
    fn clusters(&self, row: &Row, across: Across) -> Vec<Cluster> {
        let mut x = self.left(row, across);
        if row.rtl && row.ellipsis {
            let ellipsis = self.ellipsis.iter().map(|glyph| self.size * glyph.advance);
            x += ellipsis.sum::<f32>();
        }
        let mut clusters: Vec<Cluster> = Vec::new();
        for stretch in self.stretches(row) {
            let rtl = stretch.is_rtl();
            let first = clusters.len();
            let (mut byte, mut width) = (stretch.byte, 0.0);
            for glyph in &self.glyphs[stretch.glyphs] {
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

    /// The row a caret is on, and how far across it.
    pub(crate) fn caret(&self, text: &str, at: Position, across: Across) -> (usize, f32) {
        let row = self.row_of(at);
        let shown = &self.rows[row];
        if !self.turned.is_empty() {
            let caret = caret_among(&self.clusters(shown, across), text, at);
            return (row, caret.unwrap_or_else(|| self.left(shown, across)));
        }
        let mut x = self.left(shown, across);
        let mut byte = shown.start as usize;
        for glyph in &self.glyphs[shown.glyphs.clone()] {
            if at.byte <= byte {
                break;
            }
            let next = byte + usize::from(glyph.bytes);
            x += self.size * glyph.advance * share(&text[byte..next], at.byte - byte);
            byte = next;
        }
        (row, x)
    }

    /// The place of a caret nearest to a point across a row, the nearest there is.
    pub(crate) fn position_at(&self, text: &str, row: usize, x: f32, across: Across) -> Position {
        let row = row.min(self.rows.len() - 1);
        let shown = &self.rows[row];
        let next = self.rows.get(row + 1).map(|next| next.start as usize);
        if !self.turned.is_empty() {
            let place = position_among(&self.clusters(shown, across), text, x, next);
            return place.unwrap_or_else(|| (shown.start as usize).into());
        }
        let mut x = x - self.left(shown, across);
        let mut byte = shown.start as usize;
        let mut wide = 0.0;
        for glyph in &self.glyphs[shown.glyphs.clone()] {
            wide += self.size * glyph.advance;
            if glyph.bytes == 0 {
                continue;
            }
            let next = byte + usize::from(glyph.bytes);
            if x < wide {
                byte += letters_before(&text[byte..next], x / wide);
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

    /// Calls `each` with every row that has some of a range, and from where to where across it.
    pub(crate) fn highlight(
        &self,
        text: &str,
        range: Range<usize>,
        across: Across,
        mut each: impl FnMut(usize, f32, f32),
    ) {
        if range.is_empty() {
            return;
        }
        let first = self.row_of(range.start.into());
        for row in first..self.rows.len() {
            let shown = &self.rows[row];
            if shown.start as usize >= range.end && row > first {
                break;
            }
            let next = self.rows.get(row + 1).map(|next| next.start as usize);
            let goes_on = next.is_some_and(|next| range.end >= next);
            let edge = || across.width.unwrap_or_else(|| self.width());
            if !self.turned.is_empty() {
                let clusters = self.clusters(shown, across);
                let taken = taken(&clusters, text, &range);
                let end = shown.width + self.left(shown, across);
                let past = match (goes_on, shown.rtl) {
                    (false, _) => None,
                    (true, true) => Some([0.0, self.left(shown, across)]),
                    (true, false) => Some([end, edge().max(end)]),
                };
                for [from, to] in joined(taken, past) {
                    each(row, from, to);
                }
                continue;
            }
            let from = match row == first {
                true => self.caret(text, range.start.into(), across).1,
                false => self.left(shown, across),
            };
            let to = match goes_on {
                true => edge().max(from),
                false => self.caret(text, range.end.into(), across).1,
            };
            each(row, from, to);
        }
    }

    fn row_of(&self, at: Position) -> usize {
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

/// How far across a row a caret is, at the edge of the letter it is beside; `None` with none.
fn caret_among(clusters: &[Cluster], text: &str, at: Position) -> Option<f32> {
    let ends_here = |cluster: &&Cluster| cluster.bytes.end == at.byte;
    let before = clusters.iter().find(ends_here);
    let after = (clusters.iter()).find(|cluster| cluster.bytes.contains(&at.byte));
    let beside = match at.upstream {
        true => before.or(after),
        false => after.or(before),
    };
    let last = || clusters.iter().max_by_key(|cluster| cluster.bytes.end);
    let beside = beside.or_else(last)?;
    Some(beside.caret(text, at.byte.min(beside.bytes.end)))
}

/// The place of a caret nearest to a point across a row, before which byte the next one starts.
fn position_among(
    clusters: &[Cluster],
    text: &str,
    x: f32,
    next: Option<usize>,
) -> Option<Position> {
    let past = |cluster: &&Cluster| x < cluster.left + cluster.width;
    let under = clusters.iter().find(past).or(clusters.last())?;
    let part = (x - under.left) / under.width.max(f32::MIN_POSITIVE);
    let part = if under.rtl { 1.0 - part } else { part };
    let byte = under.bytes.start + letters_before(&text[under.bytes.clone()], part.min(1.0));
    let after = (clusters.iter()).find(|cluster| cluster.bytes.contains(&byte));
    let is_elsewhere = match after {
        Some(after) => (after.caret(text, byte) - under.caret(text, byte)).abs() > 0.01,
        None => next == Some(byte),
    };
    Some(Position {
        byte,
        upstream: byte == under.bytes.end && is_elsewhere,
    })
}

/// Joins the parts of a row that touch, along with what is past its end.
fn joined(parts: Vec<[f32; 2]>, past: Option<[f32; 2]>) -> Vec<[f32; 2]> {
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

/// How much of a cluster's width comes before a byte of it: its letters share it alike.
fn share(cluster: &str, byte: usize) -> f32 {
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

/// The bytes of the letters of a cluster that are before a part of its width, to the nearest.
fn letters_before(cluster: &str, part: f32) -> usize {
    let letters = cluster.graphemes(true).count();
    let before = (part.max(0.0) * letters as f32).round() as usize;
    cluster.graphemes(true).take(before).map(str::len).sum()
}
