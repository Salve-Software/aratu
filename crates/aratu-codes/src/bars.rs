//! Codes made of bars, which one line across them is enough to read.

mod candidates;
mod code128;
mod ean;
mod itf;
mod scan_line;
#[cfg(test)]
mod tests;
mod widths;

use crate::scan::Image;
use crate::{Code, CodeKind};
use candidates::{Candidate, candidates};
use scan_line::codes_across;

const LINES: [f32; 7] = [0.0, 5.0, -5.0, 11.0, -11.0, 18.0, -18.0];
const LINES_WITHOUT_A_CODE: usize = 3;
const LINES_THAT_AGREE: usize = 2;

pub(crate) fn find(image: Image, kinds: &[CodeKind]) -> Vec<Code> {
    let mut found = Vec::new();
    for candidate in candidates(image.luma) {
        let code = code_at(image, candidate, kinds, &found);
        found.extend(code);
    }
    found
}

// A line that leaves an ITF through its side may end with what looks like its stop, so the longest text is the right one.
fn code_at(image: Image, candidate: Candidate, kinds: &[CodeKind], known: &[Code]) -> Option<Code> {
    let mut read: Vec<(Code, usize)> = Vec::new();
    for (at, pixels) in LINES.into_iter().enumerate() {
        let is_certain = |(code, lines): &(Code, usize)| {
            *lines >= LINES_THAT_AGREE && code.kind != CodeKind::Itf
        };
        if at == LINES_WITHOUT_A_CODE && read.is_empty() || read.iter().any(is_certain) {
            break;
        }
        for code in codes_across(image, candidate.moved_along_bars(pixels), kinds) {
            if known.contains(&code) {
                return None;
            }
            match read.iter_mut().find(|(other, _)| *other == code) {
                Some((_, lines)) => *lines += 1,
                None => read.push((code, 1)),
            }
        }
    }
    read.retain(|(_, lines)| *lines >= LINES_THAT_AGREE);
    let longest = read
        .into_iter()
        .max_by_key(|(code, lines)| (code.text.len(), *lines));
    longest.map(|(code, _)| code)
}

/// Returns the bars of a text from left to right: `true` for each module that is dark. A margin of ten modules belongs
/// on both sides. `None` for what the kind cannot say, and for a wrong check digit.
pub fn bars(kind: CodeKind, text: &str) -> Option<Vec<bool>> {
    let widths = match kind {
        CodeKind::Qr => return None,
        CodeKind::Ean13 => ean::write::<13>(text)?,
        CodeKind::Ean8 => ean::write::<8>(text)?,
        CodeKind::Code128 => code128::write(text)?,
        CodeKind::Itf => itf::write(text)?,
    };
    let runs = widths.iter().enumerate();
    let modules =
        runs.flat_map(|(at, width)| std::iter::repeat_n(at % 2 == 0, usize::from(*width)));
    Some(modules.collect())
}
