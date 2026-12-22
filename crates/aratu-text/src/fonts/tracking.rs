//! The spacing a font asks for at each size, in its `trak` table.

use std::ops::Range;
use std::sync::Arc;

use aratu_fonts::Bytes;
use read_fonts::model::{Blob, Font, TableFunction};
use read_fonts::types::{Fixed, Tag};
use read_fonts::{FontRef, TableProvider};

use super::Fonts;

const TRACKS: Tag = Tag::new(b"trak");

/// The size in points the shaper takes a text to have, when it spreads glyphs as their font asks.
pub(super) const UNTOLD: f32 = 12.0;

/// A table of a font file, which stays mapped as long as the table is used.
struct Table {
    bytes: Bytes,
    at: Range<usize>,
}

impl AsRef<[u8]> for Table {
    fn as_ref(&self) -> &[u8] {
        &(*self.bytes).as_ref()[self.at.clone()]
    }
}

/// A font the shaper does not see the tracks of: it would spread its glyphs whatever their size.
pub(super) fn without_tracks(bytes: &Bytes, index: u32) -> Option<Font> {
    let font = FontRef::from_index((**bytes).as_ref(), index).ok()?;
    let records = font.table_directory().table_records().iter();
    let tables = records.map(|table| {
        let start = table.offset() as usize;
        (table.tag(), start..start + table.length() as usize)
    });
    let tables: Vec<_> = tables.filter(|(tag, _)| *tag != TRACKS).collect();
    let bytes = bytes.clone();
    let table = move |tag: Tag| {
        let (_, at) = tables.iter().find(|(own, _)| *own == tag)?;
        let (bytes, at) = (bytes.clone(), at.clone());
        (*bytes).as_ref().get(at.clone())?;
        Some(Blob::Shared(Arc::new(Table { bytes, at })))
    };
    Font::new(TableFunction::new(Arc::new(table)), 0)
}

/// What some tracks spread glyphs by at a size, between the ones for the sizes around it.
pub(super) fn spread_at(tracks: &[[f32; 2]], size: f32) -> f32 {
    let after = tracks.partition_point(|[at, _]| *at < size);
    let below = after.checked_sub(1).map(|at| tracks[at]);
    match (below, tracks.get(after).copied()) {
        (Some([from, low]), Some([to, high])) => low + (high - low) * (size - from) / (to - from),
        (Some([_, spread]), None) | (None, Some([_, spread])) => spread,
        (None, None) => 0.0,
    }
}

/// How much a font spreads its glyphs at each size it names, in ems, in its normal track.
pub(super) fn tracks(font: &Font) -> Option<Vec<[f32; 2]>> {
    let table = font.tables().trak().ok()?;
    let across = table.horiz()?.ok()?;
    let data = table.offset_data();
    let sizes = across.size_table(data)?;
    let tracks = across.track_table();
    let normal = tracks.iter().find(|track| track.track() == Fixed::ZERO);
    let normal = normal.or(tracks.first())?;
    let spreads = normal.per_size_values(data, across.n_sizes())?;
    let em = f32::from(font.units_per_em());
    let pairs = sizes.iter().zip(spreads);
    Some(
        pairs
            .map(|(size, spread)| [size.get().to_f32(), f32::from(spread.get()) / em])
            .collect(),
    )
}

impl Fonts {
    /// What a font spreads its glyphs by at a size in points, in ems.
    pub(crate) fn tracking(&self, cut: u16, size: f32) -> f32 {
        spread_at(&self.faces[usize::from(self.cut(cut).face)].tracks, size)
    }
}
