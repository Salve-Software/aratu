//! Chooses the rows of a line together, for the least room to be left in them, as minikin does for
//! the texts of Android.

use super::shaped_row::clusters;
use super::wrap::{LimitRange, Place};
use super::{Line, Lines, Row, Rows, Word};
use crate::pixel_grid::PixelGrid;
use crate::words::Shaper;

const ROW_TOO_WIDE: f32 = 1e12;
const BREAK_IN_WORD: f32 = 1e10;
const BREAK_IN_WORD_BEFORE_LAST_ROW: f32 = 4.0 * BREAK_IN_WORD;

#[derive(Clone, Copy, Debug)]
pub(crate) struct Break {
    next: Place,
    solid_end: u32,
    is_in_word: bool,
    pixels: f64,
    solid_pixels: f64,
    cost: f32,
    row_start: u32,
}

impl Break {
    fn at(next: Place, pixels: f64) -> Self {
        Self {
            next,
            solid_end: next.byte,
            is_in_word: false,
            pixels,
            solid_pixels: pixels,
            cost: 0.0,
            row_start: 0,
        }
    }
}

impl Lines {
    pub(super) fn break_optimally(
        &self,
        line: &Line,
        first: u32,
        limit: f32,
        shaper: &mut Shaper,
        rows: &mut Rows,
    ) -> LimitRange {
        let rows_before = rows.len();
        if line.widest_word <= limit {
            let valid_limits = self.break_words(line, first, limit, shaper, rows);
            if rows.len() <= rows_before + 2 || has_tab(line, shaper.text) {
                return valid_limits;
            }
            rows.truncate(rows_before);
        }
        let grid = shaper.grid;
        let mut breaks = std::mem::take(shaper.breaks);
        breaks.clear();
        self.add_breaks(line, first, limit, shaper, &mut breaks);
        let room = grid.to_pixels(limit);
        choose_rows(&mut breaks, room, grid.font_size() * room);
        push_rows(line, &breaks, grid, rows);
        rows[rows_before..].reverse();
        *shaper.breaks = breaks;
        LimitRange::only(limit)
    }

    fn add_breaks(
        &self,
        line: &Line,
        first: u32,
        limit: f32,
        shaper: &mut Shaper,
        breaks: &mut Vec<Break>,
    ) {
        let grid = shaper.grid;
        let start = Place {
            byte: line.start,
            word: first,
            skipped: 0,
        };
        let mut end = Break::at(start, 0.0);
        breaks.push(end);
        let words = &self.words[first as usize..line.end_word as usize];
        for parts in words.chunk_by(|_, word| word.is_joined() || word.is_blank()) {
            let solid = parts.iter().filter(|word| !word.is_blank());
            let is_too_wide = solid.map(|word| word.width).sum::<f32>() > limit;
            for word in parts {
                if !word.is_blank() {
                    if is_too_wide {
                        self.add_breaks_in_word(*word, end, shaper, breaks);
                    }
                    end.solid_end = end.next.byte + word.bytes_before_space();
                    end.solid_pixels = end.pixels + f64::from(grid.to_pixels(word.width));
                }
                end.next = end.next.after(*word);
                end.pixels += f64::from(grid.to_pixels(self.advance(*word)));
            }
            breaks.push(end);
        }
    }

    fn add_breaks_in_word(
        &self,
        word: Word,
        Break { next, pixels, .. }: Break,
        shaper: &mut Shaper,
        breaks: &mut Vec<Break>,
    ) {
        let mut glyphs = Vec::new();
        self.shape_word(word, next.byte as usize, shaper, &mut glyphs);
        let mut letter = Break {
            is_in_word: true,
            ..Break::at(next, pixels)
        };
        for (bytes, advance) in clusters(&glyphs) {
            let is_first = letter.next.skipped == 0 && !word.is_joined();
            if advance > 0.0 && !is_first {
                letter.solid_end = letter.next.byte;
                letter.solid_pixels = letter.pixels;
                breaks.push(letter);
            }
            letter.next.byte += bytes as u32;
            letter.next.skipped += bytes as u32;
            letter.pixels += f64::from(shaper.grid.to_pixels(self.size * advance));
        }
    }
}

fn push_rows(line: &Line, breaks: &[Break], grid: PixelGrid, from_the_last: &mut Rows) {
    let last = breaks.len() - 1;
    let mut at = last;
    while at > 0 {
        let end = &breaks[at];
        let start = &breaks[end.row_start as usize];
        let is_blank = end.solid_end <= start.next.byte;
        let (end_byte, pixels) = if at == last || is_blank {
            (end.next.byte, end.pixels)
        } else {
            (end.solid_end, end.solid_pixels)
        };
        from_the_last.push(Row {
            start: start.next.byte,
            end: end_byte,
            word: start.next.word,
            skipped: start.next.skipped,
            width: grid.to_points((pixels - start.pixels) as f32),
            ellipsis: false,
            rtl: line.rtl,
        });
        at = end.row_start as usize;
    }
}

fn has_tab(line: &Line, text: &str) -> bool {
    let from = line.start as usize;
    text[from..from + line.length as usize].contains('\t')
}

// A row costs the square of the pixels left in it, and as much as any other to have few of them. The
// last one may have any width, so that up to two are the same as one after the other.
fn choose_rows(breaks: &mut [Break], room: f32, cost_of_row: f32) {
    let mut first_start = 0;
    for at in 1..breaks.len() {
        let is_last = at + 1 == breaks.len();
        let (starts, ends) = breaks.split_at_mut(at);
        let end = &mut ends[0];
        let fits_from = end.solid_pixels - f64::from(room);
        let mut least = f32::MAX;
        let mut left_cost = 0.0;
        for (at, start) in starts.iter().enumerate().skip(first_start) {
            if start.cost + left_cost >= least {
                continue;
            }
            let left = (start.pixels - fits_from) as f32;
            let mut cost = if left < 0.0 {
                first_start = at + 1;
                start.cost + ROW_TOO_WIDE
            } else {
                left_cost = if is_last { 0.0 } else { left * left };
                start.cost + left_cost
            };
            if is_last && start.is_in_word && left >= 0.0 {
                cost += BREAK_IN_WORD_BEFORE_LAST_ROW;
            }
            if cost <= least {
                least = cost;
                end.row_start = at as u32;
            }
        }
        if end.is_in_word {
            least += BREAK_IN_WORD;
        }
        end.cost = least + cost_of_row;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: Place = Place {
        byte: 0,
        word: 0,
        skipped: 0,
    };

    fn rows_of(widths: &[f64], space: f64, room: f32, cost_of_row: f32) -> Vec<usize> {
        let mut breaks = vec![Break::at(START, 0.0)];
        let mut pixels = 0.0;
        for width in widths {
            breaks.push(Break {
                solid_pixels: pixels + width,
                ..Break::at(START, pixels + width + space)
            });
            pixels += width + space;
        }
        choose_rows(&mut breaks, room, cost_of_row);
        let mut ends = Vec::new();
        let mut at = widths.len();
        while at > 0 {
            ends.push(at);
            at = breaks[at].row_start as usize;
        }
        ends.reverse();
        ends
    }

    // `The quick brown fox jumps over the lazy dog and keeps running through the forest until night
    // falls.` in a `TextView` of Android 17, with a size of 36.75 pixels: how wide its words are, and
    // the word that ends each row.
    const WORDS: [f64; 18] = [
        60.0,
        86.0,
        99.648_437_5,
        51.632_812_5,
        100.0,
        68.511_718_75,
        51.0,
        64.0,
        61.0,
        60.0,
        94.648_437_5,
        121.0,
        124.648_437_5,
        51.0,
        95.667_968_75,
        70.0,
        81.0,
        80.0,
    ];
    const SPACE: f64 = 9.0;
    const ROWS: [(f32, &[usize]); 9] = [
        (260.0, &[2, 4, 7, 10, 12, 14, 16, 18]),
        (280.0, &[3, 6, 10, 12, 14, 17, 18]),
        (300.0, &[3, 6, 10, 12, 15, 18]),
        (350.0, &[3, 7, 11, 14, 17, 18]),
        (400.0, &[4, 8, 12, 16, 18]),
        (450.0, &[5, 11, 15, 18]),
        (500.0, &[5, 11, 16, 18]),
        (700.0, &[8, 15, 18]),
        (800.0, &[10, 18]),
    ];

    #[test]
    fn rows_end_where_those_of_a_text_view_do() {
        for (room, rows) in ROWS {
            assert_eq!(
                rows_of(&WORDS, SPACE, room, 36.0 * room),
                rows,
                "in {room} pixels"
            );
        }
    }
}
