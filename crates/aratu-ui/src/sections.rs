use std::rc::Rc;

use crate::{Element, Memo, memo, variable_list};

/// A header and its rows, with their heights in points.
#[derive(Clone, Debug, PartialEq)]
pub struct Section {
    pub header_height: f32,
    pub row_heights: Vec<f32>,
}

/// The section and index that a row of a `section_list` shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SectionRow {
    Header { section: usize },
    Item { section: usize, index: usize },
}

/// A list of sections with headers. See `sticky_headers`.
#[track_caller]
pub fn section_list(
    sections: impl IntoIterator<Item = Section>,
    row: impl Fn(Memo<SectionRow>) -> Element + 'static,
) -> Element {
    let mut headers = Vec::new();
    let mut heights = Vec::new();
    for section in sections {
        headers.push(heights.len());
        heights.push(section.header_height);
        heights.extend(section.row_heights);
    }
    let headers: Rc<[usize]> = headers.into();
    let heads = Rc::clone(&headers);
    let mut list = variable_list(heights, move |index| {
        let headers = Rc::clone(&headers);
        row(memo(move || locate(&headers, index.get())))
    });
    if let Some(rows) = list.scroll.as_mut().and_then(|scroll| scroll.rows.as_mut()) {
        let is_header = Rc::clone(&heads);
        rows.kinds = Some(Rc::new(move |index| {
            u64::from(is_header.binary_search(&index).is_ok())
        }));
        rows.headers = Some(heads);
    }
    list
}

fn locate(headers: &[usize], flat: usize) -> SectionRow {
    match headers.binary_search(&flat) {
        Ok(section) => SectionRow::Header { section },
        Err(next) => {
            let section = next - 1;
            SectionRow::Item {
                section,
                index: flat - headers[section] - 1,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use aratu_scene::Scene;

    use super::*;
    use crate::host::{flush, gestures};
    use crate::{Rgba, mount, row, signal};

    #[test]
    fn empty_sections_keep_their_own_headers() {
        let headers = [0, 1, 4, 5];
        assert_eq!(locate(&headers, 0), SectionRow::Header { section: 0 });
        assert_eq!(locate(&headers, 1), SectionRow::Header { section: 1 });
        assert_eq!(
            locate(&headers, 3),
            SectionRow::Item {
                section: 1,
                index: 1
            }
        );
        assert_eq!(locate(&headers, 5), SectionRow::Header { section: 3 });
        assert_eq!(
            locate(&headers, 6),
            SectionRow::Item {
                section: 3,
                index: 0
            }
        );
    }

    #[test]
    fn a_recycled_row_reads_the_new_section_on_tap() {
        let position = signal(0.0);
        let tapped = signal(None);
        let sections = (0..1000).map(|_| Section {
            header_height: 20.0,
            row_heights: vec![30.0, 50.0],
        });
        let root = section_list(sections, move |entry| {
            row()
                .background(Rgba::BLACK)
                .on_tap(move || tapped.set(Some(entry.get())))
        })
        .position(position)
        .fill();
        let mut scene = Scene::new();
        mount(&mut scene, root, 100.0, 100.0, 1.0);
        for section in [0, 900, 3] {
            position.set((section * 100) as f64);
            flush::flush(&mut scene, 100.0, 100.0, 1.0);
            for (y, expected) in [
                (5.0, SectionRow::Header { section }),
                (25.0, SectionRow::Item { section, index: 0 }),
                (99.0, SectionRow::Item { section, index: 1 }),
            ] {
                let hit =
                    gestures::handlers::tappable_at(&scene, 50.0, y).expect("a tappable entry");
                gestures::handlers::tap(hit);
                assert_eq!(tapped.get(), Some(expected));
            }
            assert!(scene.layers()[1].quads.len() <= 7);
        }
    }

    #[test]
    fn no_sections_build_no_rows() {
        let mut scene = Scene::new();
        let root = section_list([], |_| panic!("there are no entries")).fill();
        mount(&mut scene, root, 100.0, 100.0, 1.0);
        assert!(scene.hit_test(50.0, 50.0).is_none());
    }
}
