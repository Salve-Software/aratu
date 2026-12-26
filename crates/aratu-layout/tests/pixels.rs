//! What a layout does with lengths that are not whole pixels, as on most Android phones.

use aratu_layout::{Align, AvailableWidth, Axis, Justify, Length, Measure, Side, Style, Tree};

const SCALE: f32 = 2.625;
const WINDOW: [f32; 2] = [1080.0 / SCALE, 2400.0 / SCALE];
const TEXT: [f32; 2] = [37.42, 21.0];

struct Texts;

impl Measure for Texts {
    fn width(&mut self, _: usize, room: AvailableWidth) -> f32 {
        match room {
            AvailableWidth::Definite(width) => {
                assert!(width >= TEXT[0], "the text would wrap in {width}");
                TEXT[0]
            }
            AvailableWidth::MinContent | AvailableWidth::MaxContent => TEXT[0],
        }
    }

    fn height(&mut self, _: usize, width: f32) -> f32 {
        assert!(width >= TEXT[0], "the text would wrap in {width}");
        TEXT[1]
    }

    fn baseline(&mut self, _: usize, _: f32) -> f32 {
        15.0
    }
}

fn row() -> Style {
    Style::new(Axis::Horizontal)
}

fn sized(mut style: Style, [width, height]: [f32; 2]) -> Style {
    style.set(Side::Width, Length::Points(width));
    style.set(Side::Height, Length::Points(height));
    style
}

fn screen(root: Style, children: impl IntoIterator<Item = Style>) -> Tree {
    let mut tree = Tree::new();
    tree.insert(0, sized(root, WINDOW), false);
    for (at, style) in children.into_iter().enumerate() {
        tree.insert(at + 1, style, false);
        tree.append(0, at + 1);
    }
    tree
}

fn pixels(tree: &Tree, node: usize) -> [f32; 4] {
    tree.rect(node).map(|points| {
        let pixels = points * SCALE;
        assert!((pixels - pixels.round()).abs() < 0.01, "{pixels} pixels");
        pixels.round()
    })
}

fn in_first_line(tree: &Tree, count: usize) -> usize {
    let is_first = |node: &usize| tree.rect(*node)[1] == tree.rect(1)[1];
    (1..=count).filter(is_first).count()
}

#[test]
fn boxes_of_one_size_are_the_same_wherever_they_are() {
    let mut grid = Style {
        wraps: true,
        justify: Justify::Center,
        align: Align::Start,
        ..row()
    };
    grid.set_gaps([11.0; 2]);
    grid.set_padding([7.0; 4]);
    let mut tree = screen(grid, [sized(row(), [66.0, 66.0]); 23]);
    tree.compute(0, WINDOW, SCALE, &mut Texts);
    for node in 1..=23 {
        assert_eq!(pixels(&tree, node)[2..], [173.0, 173.0]);
    }
}

#[test]
fn boxes_that_share_a_row_leave_no_pixel_between_them() {
    for count in 1..40 {
        let shares = Style { grow: 1.0, ..row() };
        let mut tree = screen(row(), vec![shares; count]);
        tree.compute(0, WINDOW, SCALE, &mut Texts);
        let mut end = 0.0;
        for node in 1..=count {
            let [x, _, width, _] = pixels(&tree, node);
            assert_eq!(x, end, "box {node} of {count}");
            end = x + width;
        }
        assert_eq!(end, 1080.0);
    }
}

#[test]
fn a_line_is_never_thinner_than_a_pixel() {
    let mut tree = screen(
        row(),
        [sized(row(), [0.2, 10.0]), sized(row(), [0.0, 10.0])],
    );
    tree.compute(0, WINDOW, SCALE, &mut Texts);
    assert_eq!(pixels(&tree, 1)[2], 1.0);
    assert_eq!(pixels(&tree, 2)[2], 0.0);
}

#[test]
fn a_text_gets_all_the_width_it_asks_for() {
    let mut tree = screen(row(), []);
    tree.insert(1, row(), true);
    tree.append(0, 1);
    tree.compute(0, WINDOW, SCALE, &mut Texts);
    let [_, _, width, _] = tree.rect(1);
    assert!((TEXT[0]..TEXT[0] + 1.0 / SCALE).contains(&width));
}

#[test]
fn as_many_boxes_fit_in_a_line_as_an_app_works_out() {
    for count in 2..9 {
        for (gap, padding) in [(8.0, 16.0), (12.0, 17.0), (11.0, 13.0), (0.0, 0.5)] {
            let mut page = Style {
                wraps: true,
                ..row()
            };
            page.set_gaps([gap; 2]);
            page.set_padding([padding; 4]);
            let gaps = gap * (count - 1) as f32;
            let width = (WINDOW[0] - 2.0 * padding - gaps) / count as f32;
            let mut tree = screen(page, vec![sized(row(), [width, 40.0]); 2 * count]);
            tree.compute(0, WINDOW, SCALE, &mut Texts);
            assert_eq!(in_first_line(&tree, 2 * count), count, "{gap} apart");
        }
    }
}

#[test]
fn a_box_that_is_a_pixel_too_wide_goes_to_the_next_line() {
    let page = Style {
        wraps: true,
        ..row()
    };
    let widths = [137.0, 137.0, 138.0];
    let mut tree = screen(page, widths.map(|width| sized(row(), [width, 40.0])));
    tree.compute(0, WINDOW, 1.0, &mut Texts);
    assert_eq!(in_first_line(&tree, 3), 2);
}

#[test]
fn a_new_scale_lays_everything_out_again() {
    let mut tree = screen(row(), [sized(row(), [66.0, 66.0])]);
    tree.compute(0, WINDOW, SCALE, &mut Texts);
    tree.compute(0, WINDOW, 1.0, &mut Texts);
    assert_eq!(tree.rect(1), [0.0, 0.0, 66.0, 66.0]);
}

struct Rows(f32);

impl Measure for Rows {
    fn width(&mut self, _: usize, _: AvailableWidth) -> f32 {
        TEXT[0]
    }

    fn height(&mut self, node: usize, _: f32) -> f32 {
        node as f32 * self.0
    }

    fn baseline(&mut self, _: usize, _: f32) -> f32 {
        15.0
    }
}

#[test]
fn a_text_has_room_for_the_least_part_of_a_pixel_and_no_more() {
    const COUNT: usize = 40;
    for (row, scale) in [(11.933_594, 3.0), (20.287_11, 3.0), (53.0 / SCALE, SCALE)] {
        let mut tree = Tree::new();
        tree.insert(0, sized(Style::new(Axis::Vertical), WINDOW), false);
        for node in 1..=COUNT {
            let mut text = Style::new(Axis::Horizontal);
            text.align_self = Some(Align::Start);
            tree.insert(node, text, true);
            tree.append(0, node);
        }
        tree.compute(0, WINDOW, scale, &mut Rows(row));
        for node in 1..=COUNT {
            let exact = f64::from(row) * f64::from(scale) * node as f64;
            let is_whole = (exact - exact.round()).abs() < 1e-4;
            let wanted = if is_whole {
                exact.round()
            } else {
                exact.ceil()
            };
            let [.., height] = tree.rect(node);
            let height = f64::from((height * scale).round());
            assert_eq!(height, wanted, "{node} rows of {row}");
        }
    }
}
