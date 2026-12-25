use aratu_layout::{AvailableWidth, Axis, Length, Measure, Side, Style, Tree};

const PARENT: usize = 0;
const CHILD: usize = 1;

struct Words;

impl Measure for Words {
    fn width(&mut self, _: usize, room: AvailableWidth) -> f32 {
        match room {
            AvailableWidth::MinContent => 40.0,
            AvailableWidth::MaxContent => 200.0,
            AvailableWidth::Definite(width) => width.clamp(40.0, 200.0),
        }
    }

    fn height(&mut self, _: usize, width: f32) -> f32 {
        20.0 * (200.0 / width).ceil()
    }

    fn baseline(&mut self, _: usize, _: f32) -> f32 {
        15.0
    }
}

// The words are 200 wide, in one that is 80 wide.
fn size_of_words(style: Style) -> [f32; 2] {
    let mut parent = Style::new(Axis::Vertical);
    parent.set(Side::Width, Length::Points(80.0));
    let mut tree = Tree::new();
    tree.insert(PARENT, parent, false);
    tree.insert(CHILD, style, true);
    tree.append(PARENT, CHILD);
    tree.compute(PARENT, [400.0, 400.0], 1.0, &mut Words);
    let [_, _, width, height] = tree.rect(CHILD);
    [width, height]
}

fn absolute(sides: &[(Side, f32)]) -> Style {
    let mut style = Style {
        absolute: true,
        max_content: true,
        ..Style::default()
    };
    for (side, points) in sides {
        style.set(*side, Length::Points(*points));
    }
    style
}

#[test]
fn an_absolute_node_may_be_as_wide_as_its_content() {
    assert_eq!(size_of_words(absolute(&[])), [200.0, 20.0]);
    assert_eq!(
        size_of_words(absolute(&[(Side::Left, 10.0)])),
        [200.0, 20.0]
    );
}

#[test]
fn without_it_the_content_wraps_at_the_width_of_the_parent() {
    let style = Style {
        max_content: false,
        ..absolute(&[])
    };
    assert_eq!(size_of_words(style), [80.0, 60.0]);
}

#[test]
fn a_width_of_its_own_comes_first() {
    let limited = absolute(&[(Side::MaxWidth, 120.0)]);
    assert_eq!(size_of_words(limited), [120.0, 40.0]);
    let sized = absolute(&[(Side::Width, 50.0)]);
    assert_eq!(size_of_words(sized), [50.0, 80.0]);
    let held = absolute(&[(Side::Left, 10.0), (Side::Right, 10.0)]);
    assert_eq!(size_of_words(held), [60.0, 80.0]);
}

#[test]
fn a_node_in_the_flow_stretches_as_ever() {
    let style = Style {
        absolute: false,
        ..absolute(&[])
    };
    assert_eq!(size_of_words(style), [80.0, 60.0]);
}
