//! The size-dependent tracking of a font, from its `trak` table.

use std::ops::Range;
use std::sync::Arc;

use aratu_fonts::Bytes;
use read_fonts::model::{Blob, Font, TableFunction};
use read_fonts::types::{Fixed, Tag};
use read_fonts::{FontRef, TableProvider};

use super::Fonts;

const TRAK: Tag = Tag::new(b"trak");

// The size harfrust assumes when it applies `trak` by itself.
pub(super) const ASSUMED_SIZE: f32 = 12.0;

struct Table {
    bytes: Bytes,
    at: Range<usize>,
}

impl AsRef<[u8]> for Table {
    fn as_ref(&self) -> &[u8] {
        &(*self.bytes).as_ref()[self.at.clone()]
    }
}

pub(super) fn without_trak(bytes: &Bytes, index: u32) -> Option<Font> {
    let font = FontRef::from_index((**bytes).as_ref(), index).ok()?;
    let records = font.table_directory().table_records().iter();
    let tables = records.map(|table| {
        let start = table.offset() as usize;
        (table.tag(), start..start + table.length() as usize)
    });
    let tables: Vec<_> = tables.filter(|(tag, _)| *tag != TRAK).collect();
    let bytes = bytes.clone();
    let table = move |tag: Tag| {
        let (_, at) = tables.iter().find(|(own, _)| *own == tag)?;
        let (bytes, at) = (bytes.clone(), at.clone());
        (*bytes).as_ref().get(at.clone())?;
        Some(Blob::Shared(Arc::new(Table { bytes, at })))
    };
    Font::new(TableFunction::new(Arc::new(table)), 0)
}

pub(super) fn tracking_at(tracks: &[[f32; 2]], size: f32) -> f32 {
    let after = tracks.partition_point(|[at, _]| *at < size);
    let below = after.checked_sub(1).map(|at| tracks[at]);
    match (below, tracks.get(after).copied()) {
        (Some([from, low]), Some([to, high])) => low + (high - low) * (size - from) / (to - from),
        (Some([_, value]), None) | (None, Some([_, value])) => value,
        (None, None) => 0.0,
    }
}

pub(super) fn read_tracking(font: &Font) -> Option<Vec<[f32; 2]>> {
    let table = font.tables().trak().ok()?;
    let across = table.horiz()?.ok()?;
    let data = table.offset_data();
    let sizes = across.size_table(data)?;
    let tracks = across.track_table();
    let normal = tracks.iter().find(|track| track.track() == Fixed::ZERO);
    let normal = normal.or(tracks.first())?;
    let values = normal.per_size_values(data, across.n_sizes())?;
    let em = f32::from(font.units_per_em());
    let pairs = sizes.iter().zip(values);
    Some(
        pairs
            .map(|(size, value)| [size.get().to_f32(), f32::from(value.get()) / em])
            .collect(),
    )
}

impl Fonts {
    pub(crate) fn tracking(&self, cut: u16, size: f32) -> f32 {
        tracking_at(
            &self.faces[usize::from(self.instance(cut).face)].tracking,
            size,
        )
    }
}
