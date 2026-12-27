//! The frames of an animated PNG.

use std::time::Duration;

use crc32fast::Hasher;

use super::canvas::{Leaves, Place};
use super::{Format, Part, Plays, part_of};
use crate::PNG;

pub(super) const FORMAT: Format = Format {
    begins_with: PNG,
    plays_if_it_moves,
    size: |file| Some([number(file, 16)?, number(file, 20)?]),
    first: |_| Some(PNG.len()),
    take_next,
};

fn number(file: &[u8], at: usize) -> Option<u32> {
    part_of(file, at).map(u32::from_be_bytes)
}

// Returns its name, what is in it, and where the next one is.
fn chunk(file: &[u8], at: usize) -> Option<(&[u8], &[u8], usize)> {
    let length = number(file, at)? as usize;
    let content = file.get(at + 8..)?.get(..length)?;
    Some((&file[at + 4..at + 8], content, at + 12 + length))
}

fn add_chunk(still: &mut Vec<u8>, name: &[u8], content: &[u8]) {
    let length = (content.len() as u32).to_be_bytes();
    let mut checksum = Hasher::new();
    checksum.update(name);
    checksum.update(content);
    let checksum = checksum.finalize().to_be_bytes();
    for part in [&length, name, content, &checksum] {
        still.extend_from_slice(part);
    }
}

fn plays_if_it_moves(file: &[u8]) -> Option<Plays> {
    let mut at = PNG.len();
    loop {
        let (name, content, next) = chunk(file, at)?;
        match name {
            b"acTL" if number(content, 0)? > 1 => return number(content, 4).map(Plays::new),
            b"acTL" | b"IDAT" => return None,
            _ => at = next,
        }
    }
}

// A picture before the first control is for who shows no movement.
fn take_next(file: &[u8], at: &mut usize) -> Option<Part> {
    let (mut control, mut texels) = (None, Vec::new());
    loop {
        let (name, content, next) = chunk(file, *at)?;
        match name {
            b"fcTL" | b"IEND" if !texels.is_empty() => break,
            b"fcTL" => control = Some(content),
            b"IDAT" if control.is_some() => texels.extend_from_slice(content),
            b"fdAT" => texels.extend_from_slice(content.get(4..)?),
            _ => {}
        }
        *at = next;
    }
    let control = control?;
    let [per, under] = [20, 22].map(|at| part_of(control, at).map_or(0, u16::from_be_bytes));
    let per_second = if under == 0 { 100 } else { under };
    Some(Part {
        place: Place {
            corner: [number(control, 12)?, number(control, 16)?],
            size: [number(control, 4)?, number(control, 8)?],
            covers: *control.get(25)? == 0,
            leaves: match control[24] {
                1 => Leaves::Nothing,
                2 => Leaves::WhatWasThere,
                _ => Leaves::Itself,
            },
        },
        lasts: Duration::from_secs(per.into()) / per_second.into(),
        still: still_of(file, &control[4..12], &texels)?,
    })
}

fn still_of(file: &[u8], size: &[u8], texels: &[u8]) -> Option<Vec<u8>> {
    let (mut at, mut still) = (PNG.len(), PNG.to_vec());
    loop {
        let (name, content, next) = chunk(file, at)?;
        match name {
            b"IHDR" => add_chunk(&mut still, name, &[size, content.get(8..)?].concat()),
            b"PLTE" | b"tRNS" => add_chunk(&mut still, name, content),
            b"IDAT" => break,
            _ => {}
        }
        at = next;
    }
    add_chunk(&mut still, b"IDAT", texels);
    add_chunk(&mut still, b"IEND", &[]);
    Some(still)
}
