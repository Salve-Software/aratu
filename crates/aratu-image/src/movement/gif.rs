//! The frames of a GIF.

use std::time::Duration;

use super::canvas::{Leaves, Place};
use super::{Format, Part, Plays, part_of};

const HEADER: usize = 13;

pub(super) const FORMAT: Format = Format {
    begins_with: b"GIF8",
    plays_if_it_moves,
    size,
    first,
    take_next,
};

fn number(file: &[u8], at: usize) -> Option<u16> {
    part_of(file, at).map(u16::from_le_bytes)
}

fn length_of_colors(flags: u8) -> usize {
    if flags & 0x80 == 0 {
        0
    } else {
        3 << ((flags & 7) + 1)
    }
}

fn after_blocks(file: &[u8], mut at: usize) -> Option<usize> {
    loop {
        let length = usize::from(*file.get(at)?);
        at += 1 + length;
        if length == 0 {
            return Some(at);
        }
    }
}

fn after_picture(file: &[u8], at: usize) -> Option<usize> {
    let colors = length_of_colors(*file.get(at + 9)?);
    after_blocks(file, at + 11 + colors)
}

// A file that does not say how many times plays once, and one that says so plays once more than that.
fn plays_if_it_moves(file: &[u8]) -> Option<Plays> {
    let mut at = first(file)?;
    let mut plays = Plays::Times(1);
    let mut has_frame = false;
    loop {
        match *file.get(at)? {
            b'!' => {
                if &part_of::<12>(file, at + 2)? == b"\x0bNETSCAPE2.0" {
                    plays = match number(file, at + 16)? {
                        0 => Plays::Forever,
                        times => Plays::Times(u32::from(times) + 1),
                    };
                }
                at = after_blocks(file, at + 2)?;
            }
            b',' if has_frame => return Some(plays),
            b',' => {
                has_frame = true;
                at = after_picture(file, at)?;
            }
            _ => return None,
        }
    }
}

fn size(file: &[u8]) -> Option<[u32; 2]> {
    Some([number(file, 6)?.into(), number(file, 8)?.into()])
}

fn first(file: &[u8]) -> Option<usize> {
    Some(HEADER + length_of_colors(*file.get(10)?))
}

fn take_next(file: &[u8], at: &mut usize) -> Option<Part> {
    let mut control: &[u8] = &[];
    while *file.get(*at)? == b'!' {
        let end = after_blocks(file, *at + 2)?;
        if file[*at + 1] == 0xf9 {
            control = &file[*at..end];
        }
        *at = end;
    }
    if file[*at] != b',' {
        return None;
    }
    let (from, end) = (*at, after_picture(file, *at)?);
    *at = end;
    let still = [
        b"GIF89a",
        &file[from + 5..from + 9],
        &file[10..first(file)?],
        control,
        &[b',', 0, 0, 0, 0],
        &file[from + 5..end],
        b";",
    ];
    let side = |field| number(file, from + field).map(u32::from);
    let hundredths = number(control, 4).unwrap_or(0);
    Some(Part {
        place: Place {
            corner: [side(1)?, side(3)?],
            size: [side(5)?, side(7)?],
            covers: false,
            leaves: match control.get(3).map_or(0, |flags| flags >> 2 & 7) {
                2 => Leaves::Nothing,
                3 => Leaves::WhatWasThere,
                _ => Leaves::Itself,
            },
        },
        lasts: Duration::from_millis(10 * u64::from(hundredths)),
        still: still.concat(),
    })
}
