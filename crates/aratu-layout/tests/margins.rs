use aratu_layout::{Align, AvailableWidth, Axis, Length, Measure, Side, Style, Tree};

const WINDOW: [f32; 2] = [300.0, 400.0];

struct Letters;

impl Measure for Letters {
    fn width(&mut self, _: usize, room: AvailableWidth) -> f32 {
        match room {
            AvailableWidth::MinContent => 10.0,
            AvailableWidth::MaxContent => 400.0,
            AvailableWidth::Definite(width) => (width / 10.0).floor().min(40.0) * 10.0,
        }
    }

    fn height(&mut self, _: usize, width: f32) -> f32 {
        20.0 * (400.0 / width.max(10.0)).ceil()
    }

    fn baseline(&mut self, _: usize, _: f32) -> f32 {
        15.0
    }
}

fn row() -> Style {
    Style::new(Axis::Horizontal)
}

fn column() -> Style {
    Style::new(Axis::Vertical)
}

fn with<const COUNT: usize>(mut style: Style, sides: [(Side, Length); COUNT]) -> Style {
    for (side, length) in sides {
        style.set(side, length);
    }
    style
}

fn sized([width, height]: [f32; 2]) -> Style {
    let [width, height] = [width, height].map(Length::Points);
    with(row(), [(Side::Width, width), (Side::Height, height)])
}

fn apart(style: Style, [left, top, right, bottom]: [f32; 4]) -> Style {
    let sides = [
        (Side::MarginLeft, left),
        (Side::MarginTop, top),
        (Side::MarginRight, right),
        (Side::MarginBottom, bottom),
    ];
    with(
        style,
        sides.map(|(side, points)| (side, Length::Points(points))),
    )
}

// Lays out boxes in one of the size of the window, and tells where they are.
fn laid_out<const COUNT: usize>(screen: Style, boxes: [Style; COUNT]) -> [[f32; 4]; COUNT] {
    let mut tree = tree_of(screen, boxes);
    tree.compute(0, WINDOW, 1.0, &mut Letters);
    std::array::from_fn(|at| tree.rect(at + 1))
}

fn tree_of(screen: Style, boxes: impl IntoIterator<Item = Style>) -> Tree {
    let mut tree = Tree::new();
    let [width, height] = WINDOW.map(Length::Points);
    let screen = with(screen, [(Side::Width, width), (Side::Height, height)]);
    tree.insert(0, screen, false);
    for (at, style) in boxes.into_iter().enumerate() {
        tree.insert(at + 1, style, false);
        tree.append(0, at + 1);
    }
    tree
}

#[test]
fn margins_keep_a_box_apart_from_what_is_around_it() {
    let screen = Style {
        gaps: [10.0; 2],
        padding: [5.0; 4],
        ..row()
    };
    let grows = Style { grow: 1.0, ..row() };
    let middle = apart(sized([50.0, 30.0]), [1.0, 2.0, 3.0, 4.0]);
    let [first, middle, last] = laid_out(
        screen,
        [apart(grows, [6.0; 4]), middle, sized([20.0, 20.0])],
    );
    assert_eq!(first, [11.0, 11.0, 184.0, 378.0], "stretched between them");
    assert_eq!(middle, [212.0, 7.0, 50.0, 30.0]);
    assert_eq!(last, [275.0, 5.0, 20.0, 20.0]);
}

#[test]
fn a_box_with_margins_gives_its_parent_all_that_it_takes() {
    let mut tree = tree_of(
        Style {
            align: Align::Start,
            ..row()
        },
        [row(), column()],
    );
    for (node, parent) in [(3, 1), (4, 1), (5, 2), (6, 2)] {
        tree.insert(
            node,
            apart(sized([40.0, 30.0]), [1.0, 2.0, 3.0, 4.0]),
            false,
        );
        tree.append(parent, node);
    }
    tree.compute(0, WINDOW, 1.0, &mut Letters);
    assert_eq!(tree.rect(1)[2..], [88.0, 36.0]);
    assert_eq!(tree.rect(2)[2..], [44.0, 72.0]);
    assert_eq!(tree.rect(6), [1.0, 38.0, 40.0, 30.0]);
    assert_eq!(tree.end(6), [44.0, 72.0], "with the margins after it");
}

#[test]
fn an_automatic_margin_takes_the_room_that_is_left() {
    let auto = |sides: &[Side]| {
        let mut style = sized([50.0, 30.0]);
        for side in sides {
            style.set(*side, Length::Auto);
        }
        style
    };
    let [_, pushed, last] = laid_out(
        row(),
        [
            auto(&[]),
            auto(&[Side::MarginLeft]),
            auto(&[Side::MarginTop]),
        ],
    );
    assert_eq!(pushed, [200.0, 0.0, 50.0, 30.0]);
    assert_eq!(last, [250.0, 370.0, 50.0, 30.0]);

    let [centered, at_the_end, at_the_bottom] = laid_out(
        column(),
        [
            auto(&[Side::MarginLeft, Side::MarginRight]),
            auto(&[Side::MarginLeft]),
            auto(&[Side::MarginTop]),
        ],
    );
    assert_eq!(centered, [125.0, 0.0, 50.0, 30.0]);
    assert_eq!(at_the_end, [250.0, 30.0, 50.0, 30.0]);
    assert_eq!(at_the_bottom, [0.0, 370.0, 50.0, 30.0]);
}

#[test]
fn a_box_larger_than_the_room_starts_where_the_room_does() {
    let mut wide = sized([500.0, 30.0]);
    wide.set(Side::MarginLeft, Length::Auto);
    let mut both = wide;
    both.set(Side::MarginRight, Length::Auto);
    let [wide, both] = laid_out(column(), [wide, both]);
    assert_eq!((wide[0], both[0]), (0.0, 0.0));
}

#[test]
fn a_part_is_of_the_width_of_the_parent_on_every_side() {
    let part = Length::Fraction(0.1);
    let style = with(
        sized([50.0, 30.0]),
        [(Side::MarginLeft, part), (Side::MarginTop, part)],
    );
    let [moved] = laid_out(column(), [style]);
    assert_eq!(moved, [30.0, 30.0, 50.0, 30.0]);
}

#[test]
fn a_box_held_by_its_insets_leaves_its_margins() {
    let zero = Length::Points(0.0);
    let held = Style {
        absolute: true,
        ..row()
    };
    let across = [(Side::Left, zero), (Side::Right, zero)];
    let whole = [(Side::Top, zero), (Side::Bottom, zero)];
    let stretched = with(with(apart(held, [10.0; 4]), across), whole);
    let bar = |sides: &[Side]| {
        let size = [(Side::Width, 100.0), (Side::Height, 20.0)];
        let size = size.map(|(side, points)| (side, Length::Points(points)));
        let mut style = with(with(held, across), size);
        for side in sides {
            style.set(*side, Length::Auto);
        }
        style
    };
    let corner = apart(sized([20.0, 20.0]), [1.0, 2.0, 3.0, 4.0]);
    let corner = with(corner, [(Side::Right, zero), (Side::Bottom, zero)]);
    let corner = Style {
        absolute: true,
        ..corner
    };
    let [stretched, start, end, centered, corner] = laid_out(
        column(),
        [
            stretched,
            bar(&[Side::MarginRight]),
            bar(&[Side::MarginLeft]),
            bar(&[Side::MarginLeft, Side::MarginRight]),
            corner,
        ],
    );
    assert_eq!(stretched, [10.0, 10.0, 280.0, 380.0]);
    assert_eq!([start[0], end[0], centered[0]], [0.0, 200.0, 100.0]);
    assert_eq!(corner, [277.0, 376.0, 20.0, 20.0]);
}

#[test]
fn a_ratio_is_of_the_height_that_the_margins_leave() {
    let square = Style {
        ratio: 1.0,
        ..row()
    };
    let screen = Style {
        align: Align::Start,
        ..column()
    };
    let mut bar = row();
    bar.set(Side::Height, Length::Points(100.0));
    let mut tree = tree_of(screen, [bar]);
    tree.insert(2, apart(square, [3.0, 10.0, 4.0, 20.0]), false);
    tree.append(1, 2);
    tree.compute(0, WINDOW, 1.0, &mut Letters);
    assert_eq!(tree.rect(2), [3.0, 10.0, 70.0, 70.0]);
    assert_eq!(tree.rect(1)[2], 77.0, "the bar is as wide as it needs");
}

#[test]
fn a_text_wraps_in_what_its_margins_leave() {
    let screen = Style {
        align: Align::Start,
        ..column()
    };
    let mut tree = tree_of(screen, [column()]);
    tree.insert(2, apart(row(), [20.0, 0.0, 20.0, 0.0]), true);
    tree.append(1, 2);
    tree.compute(0, WINDOW, 1.0, &mut Letters);
    assert_eq!(tree.rect(1), [0.0, 0.0, 300.0, 40.0]);
    assert_eq!(tree.rect(2), [20.0, 0.0, 260.0, 40.0]);
}

#[test]
fn margins_count_for_boxes_on_one_baseline() {
    let by_baseline = Style {
        align: Align::Baseline,
        ..row()
    };
    let screen = Style {
        align: Align::Start,
        ..column()
    };
    let mut tree = tree_of(screen, [by_baseline, sized([10.0, 10.0])]);
    let tall = Style {
        padding: [0.0, 30.0, 0.0, 0.0],
        ..row()
    };
    for (node, style) in [(3, tall), (4, apart(row(), [0.0, 5.0, 0.0, 40.0]))] {
        let mut style = style;
        style.set(Side::Width, Length::Points(400.0));
        tree.insert(node, style, true);
        tree.append(1, node);
    }
    tree.compute(0, WINDOW, 1.0, &mut Letters);
    assert_eq!(tree.rect(3)[1], 0.0, "its letters stand 45 points down");
    assert_eq!(tree.rect(4)[1], 30.0, "and so do these");
    assert_eq!(tree.rect(1)[3], 90.0, "20 of the letters and 40 under them");
}

#[test]
fn a_box_with_an_automatic_margin_over_it_has_no_part_in_the_baseline() {
    let by_baseline = Style {
        align: Align::Baseline,
        ..row()
    };
    let mut tree = tree_of(by_baseline, [by_baseline]);
    let pushed = with(sized([10.0, 90.0]), [(Side::MarginTop, Length::Auto)]);
    tree.insert(2, pushed, false);
    tree.append(1, 2);
    for (node, parent) in [(3, 1), (4, 0)] {
        let mut style = row();
        style.set(Side::Width, Length::Points(400.0));
        tree.insert(node, style, true);
        tree.append(parent, node);
    }
    tree.compute(0, WINDOW, 1.0, &mut Letters);
    assert_eq!(tree.rect(4)[1], tree.rect(1)[1] + tree.rect(3)[1]);
}
