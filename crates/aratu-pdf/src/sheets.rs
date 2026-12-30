//! Where the pages are, one under the other, and what of them is seen. Each is as wide as the view until somebody zooms,
//! also one that lies on its side, and its points are those of that size.

use std::ops::Range;

use crate::Document;

const GAP: f32 = 10.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Sheet {
    pub(crate) top: f64,
    pub(crate) height: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Sheets {
    all: Vec<Sheet>,
    pub(crate) width: f32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct View {
    pub(crate) scrolled: [f64; 2],
    pub(crate) room: [f32; 2],
    pub(crate) zoom: f32,
}

impl Sheets {
    pub(crate) fn new(document: &Document, width: f32) -> Self {
        let mut top = 0.0;
        let sheet = |page| {
            let [wide, high] = document.size_of(page);
            let height = width * high / wide;
            let sheet = Sheet { top, height };
            top += f64::from(height + GAP);
            sheet
        };
        Self {
            all: (0..document.pages()).map(sheet).collect(),
            width,
        }
    }

    pub(crate) fn of(&self, page: usize) -> Sheet {
        let nothing = Sheet {
            top: 0.0,
            height: 0.0,
        };
        let sheet = self.all.get(page).or(self.all.last());
        sheet.copied().unwrap_or(nothing)
    }

    pub(crate) fn size(&self) -> [f32; 2] {
        [self.width, self.height() as f32]
    }

    fn height(&self) -> f64 {
        let last = self.of(self.all.len());
        last.top + f64::from(last.height)
    }

    // Two fingers may make the pages smaller than the view for a moment, and then they are in its middle.
    pub(crate) fn frame(&self, page: usize, zoom: f32) -> [f32; 4] {
        let sheet = self.of(page);
        let beside = self.width * (1.0 - zoom).max(0.0) / 2.0;
        let [top, width, height] =
            [sheet.top as f32, self.width, sheet.height].map(|side| side * zoom);
        [beside, top, width, height]
    }

    fn page_at(&self, down: f64) -> usize {
        let above = self.all.partition_point(|sheet| sheet.top <= down);
        above.saturating_sub(1)
    }

    pub(crate) fn pages_within(&self, view: View, around: f32) -> Range<usize> {
        if view.room[1] <= 0.0 || self.width <= 0.0 {
            return 0..0;
        }
        let (down, around) = (view.scrolled[1], f64::from(around));
        let ends = [down - around, down + f64::from(view.room[1]) + around];
        let [first, last] = ends.map(|down| self.page_at(down / f64::from(view.zoom)));
        first..(last + 1).min(self.all.len())
    }

    // The one of which the largest part is seen, and the last one at the end, before which others may be whole too.
    pub(crate) fn page_in_sight(&self, view: View) -> usize {
        let farthest = self.height() * f64::from(view.zoom) - f64::from(view.room[1]);
        if farthest > 1.0 && view.scrolled[1] >= farthest - 1.0 {
            return self.all.len() - 1;
        }
        let part_of = |page: usize| {
            let seen = self.seen_of(page, view, 0.0);
            seen.map_or(0.0, |[.., height]| height / self.of(page).height)
        };
        let mut pages = self.pages_within(view, 0.0);
        let first = pages.next().unwrap_or(0);
        let is_more = |best, page| {
            if part_of(page) > part_of(best) + 1e-3 {
                page
            } else {
                best
            }
        };
        pages.fold(first, is_more)
    }

    pub(crate) fn seen_of(&self, page: usize, view: View, around: f32) -> Option<[f32; 4]> {
        let sheet = self.of(page);
        let (corner, size) = ([0.0, sheet.top], [self.width, sheet.height]);
        let [across, down] = [0, 1].map(|axis| {
            let ends = [-around, view.room[axis] + around];
            ends.map(|end| {
                let on_pages = (view.scrolled[axis] + f64::from(end)) / f64::from(view.zoom);
                (on_pages - corner[axis]).clamp(0.0, f64::from(size[axis])) as f32
            })
        });
        let area = [across[0], down[0], across[1] - across[0], down[1] - down[0]];
        (area[2] > 0.0 && area[3] > 0.0).then_some(area)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TALL: [f32; 2] = [100.0, 200.0];
    const WIDE: [f32; 2] = [200.0, 100.0];

    fn view(scrolled: [f64; 2], zoom: f32) -> View {
        View {
            scrolled,
            room: [400.0, 300.0],
            zoom,
        }
    }

    #[test]
    fn each_page_is_as_wide_as_the_view() {
        let sheets = Sheets::new(&Document::blank([TALL, WIDE, TALL]), 400.0);
        assert_eq!(sheets.frame(1, 1.0), [0.0, 810.0, 400.0, 200.0]);
        assert_eq!(sheets.frame(1, 2.0), [0.0, 1_620.0, 800.0, 400.0]);
        assert_eq!(sheets.frame(0, 0.5), [100.0, 0.0, 200.0, 400.0]);
        assert_eq!(sheets.size(), [400.0, 1_820.0]);
        let last = view([0.0, 1_520.0], 1.0);
        assert_eq!(sheets.pages_within(view([0.0; 2], 1.0), 0.0), 0..1);
        assert_eq!(sheets.pages_within(view([0.0; 2], 1.0), 600.0), 0..2);
        assert_eq!(sheets.pages_within(last, 9_999.0), 0..3);
    }

    #[test]
    fn the_page_in_sight_is_the_one_that_is_seen_most() {
        let page_at = |sizes: &[[f32; 2]], down: f64| {
            let sheets = Sheets::new(&Document::blank(sizes.iter().copied()), 400.0);
            sheets.page_in_sight(view([0.0, down], 1.0))
        };
        let slides = [[200.0, 50.0]; 9];
        let pages = [0.0, 60.0, 110.0, 330.0, 680.0].map(|down| page_at(&slides, down));
        assert_eq!(pages, [0, 1, 1, 3, 8]);
        let short_at_the_end = [TALL, TALL, [200.0, 60.0]];
        let pages = [0.0, 810.0, 1_440.0].map(|down| page_at(&short_at_the_end, down));
        assert_eq!(pages, [0, 1, 2]);
        assert_eq!(page_at(&[WIDE], 0.0), 0);
    }

    #[test]
    fn a_part_of_a_page_is_seen_from_near() {
        let sheets = Sheets::new(&Document::blank([TALL, WIDE]), 400.0);
        let seen = |page, view, around| sheets.seen_of(page, view, around);
        let at_first = view([0.0; 2], 1.0);
        assert_eq!(seen(0, at_first, 0.0), Some([0.0, 0.0, 400.0, 300.0]));
        assert_eq!(seen(1, at_first, 0.0), None);
        let near = view([600.0, 1_000.0], 4.0);
        assert_eq!(seen(0, near, 0.0), Some([150.0, 250.0, 100.0, 75.0]));
        assert_eq!(seen(0, near, 40.0), Some([140.0, 240.0, 120.0, 95.0]));
        let across = view([1_200.0, 3_140.0], 4.0);
        assert_eq!(seen(0, across, 0.0), Some([300.0, 785.0, 100.0, 15.0]));
        assert_eq!(seen(1, across, 0.0), Some([300.0, 0.0, 100.0, 50.0]));
    }
}
