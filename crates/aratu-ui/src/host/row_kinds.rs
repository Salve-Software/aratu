//! Rows of several kinds. One that scrolled out of sight shows another item of its own kind only, so
//! what is built for a message never has to become a header.

use std::ops::Range;

use aratu_reactive::untrack;

use super::rows::Rows;
use super::{Host, with};
use crate::element::lists::Keys;

#[derive(Default)]
pub(super) struct KnownKinds {
    first: usize,
    kinds: Vec<u64>,
}

impl KnownKinds {
    pub(super) fn of(&self, index: usize) -> Option<u64> {
        self.kinds.get(index.checked_sub(self.first)?).copied()
    }

    fn cover(&self, rows: &Range<usize>) -> bool {
        self.first <= rows.start && rows.end <= self.first + self.kinds.len()
    }
}

struct Unknown {
    pane: usize,
    kind: Keys,
    first: usize,
    kinds: Vec<Option<u64>>,
}

impl Rows {
    pub(super) fn kind_of(&self, index: usize) -> Option<u64> {
        self.kinds.as_ref().and(self.known_kinds.of(index))
    }
}

pub(super) fn refresh_kinds() {
    let unknown = with(|host| host.unknown_kinds());
    for Unknown {
        pane,
        kind,
        first,
        kinds,
    } in unknown
    {
        let kinds = kinds.into_iter().enumerate();
        let kinds = kinds.map(|(at, known)| known.unwrap_or_else(|| untrack(|| kind(first + at))));
        let known = KnownKinds {
            first,
            kinds: kinds.collect(),
        };
        with(|host| host.set_known_kinds(pane, known));
    }
}

pub(super) fn follow_kinds(pane: usize, kind: &Keys) {
    let Some((first, count)) = with(|host| host.rows_with_kind(pane)) else {
        return;
    };
    let kinds = (first..first + count).map(|index| kind(index)).collect();
    with(|host| {
        host.set_known_kinds(pane, KnownKinds { first, kinds });
        if let Some(rows) = &mut host.panes[pane].rows {
            rows.window = (0, 0);
        }
    });
}

impl Host {
    // As many rows again on each side are asked for, so that few frames of a scroll ask.
    fn unknown_kinds(&self) -> Vec<Unknown> {
        let mut unknown = Vec::new();
        for pane in self.panes.scrollers.iter().copied() {
            let rows = self.panes[pane].rows.as_ref();
            let Some((rows, kind)) = rows.and_then(|rows| Some((rows, rows.kinds.clone()?))) else {
                continue;
            };
            let near = self.rows_near_sight(pane);
            let wanted = near.map(|near| self.as_far_as_drawn(pane, near.first..near.last));
            let Some(wanted) = wanted.filter(|wanted| !rows.known_kinds.cover(wanted)) else {
                continue;
            };
            let first = wanted.start.saturating_sub(wanted.len());
            let last = (wanted.end + wanted.len()).min(rows.heights.count());
            unknown.push(Unknown {
                pane,
                kind,
                first,
                kinds: (first..last).map(|index| rows.kind_of(index)).collect(),
            });
        }
        unknown
    }

    fn set_known_kinds(&mut self, pane: usize, known: KnownKinds) {
        if let Some(rows) = &mut self.panes[pane].rows {
            rows.known_kinds = known;
        }
    }

    // The first rows count while none is known, so that what they come from is followed.
    fn rows_with_kind(&self, pane: usize) -> Option<(usize, usize)> {
        let rows = self.panes[pane].rows.as_ref()?;
        let KnownKinds { first, kinds } = &rows.known_kinds;
        let left = rows.heights.count().checked_sub(*first)?;
        Some((*first, kinds.len().max(1).min(left)))
    }
}
