//! The frames of a WebP.

use std::time::Duration;

use super::canvas::{Leaves, Place};
use super::{Format, Part, Plays, part_of};

const HEADER: usize = 12;
const EXTENDED: &[u8] = b"WEBPVP8X";
const MOVES: u8 = 2;
const HAS_ALPHA: u8 = 0x10;

pub(super) const FORMAT: Format = Format {
    begins_with: b"RIFF",
    plays_if_it_moves,
    size,
    first: |_| Some(HEADER),
    take_next,
};

// Returns its name, what is in it, and where the next one is.
fn chunk(file: &[u8], at: usize) -> Option<(&[u8], &[u8], usize)> {
    let length = u32::from_le_bytes(part_of(file, at + 4)?) as usize;
    let content = file.get(at + 8..)?.get(..length)?;
    Some((&file[at..at + 4], content, at + 8 + length + length % 2))
}

fn number(content: &[u8], at: usize) -> Option<u32> {
    let [low, middle, high] = part_of(content, at)?;
    Some(u32::from_le_bytes([low, middle, high, 0]))
}

fn plays_if_it_moves(file: &[u8]) -> Option<Plays> {
    if file.get(8..16)? != EXTENDED || file.get(20)? & MOVES == 0 {
        return None;
    }
    let (mut at, mut plays, mut has_frame) = (HEADER, None, false);
    loop {
        let (name, content, next) = chunk(file, at)?;
        match name {
            b"ANIM" => {
                let times = u16::from_le_bytes(part_of(content, 4)?);
                plays = Some(Plays::new(times.into()));
            }
            b"ANMF" if has_frame => return plays,
            b"ANMF" => has_frame = true,
            _ => {}
        }
        at = next;
    }
}

fn size(file: &[u8]) -> Option<[u32; 2]> {
    Some([1 + number(file, 24)?, 1 + number(file, 27)?])
}

fn take_next(file: &[u8], at: &mut usize) -> Option<Part> {
    loop {
        let (name, content, next) = chunk(file, *at)?;
        *at = next;
        if name == b"ANMF" {
            return part_in(content);
        }
    }
}

fn part_in(frame: &[u8]) -> Option<Part> {
    let side = |at| number(frame, at);
    let (picture, flags) = (frame.get(16..)?, frame[15]);
    let header_with_alpha = [&b"VP8X\x0a\0\0\0"[..], &[HAS_ALPHA, 0, 0, 0], &frame[6..12]].concat();
    let header = if picture.starts_with(b"ALPH") {
        &header_with_alpha[..]
    } else {
        &[]
    };
    let length = (4 + header.len() + picture.len()) as u32;
    let still = [b"RIFF", &length.to_le_bytes()[..], b"WEBP", header, picture];
    Some(Part {
        place: Place {
            corner: [2 * side(0)?, 2 * side(3)?],
            size: [1 + side(6)?, 1 + side(9)?],
            covers: flags & 2 != 0,
            leaves: if flags & 1 == 0 {
                Leaves::Itself
            } else {
                Leaves::Nothing
            },
        },
        lasts: Duration::from_millis(side(12)?.into()),
        still: still.concat(),
    })
}
