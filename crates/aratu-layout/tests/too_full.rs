//! What gives way in a line that is too full, without being told.

use aratu_layout::{AvailableWidth, Axis, Length, Measure, Scrolls, Side, Style, Tree};

const WINDOW: [f32; 2] = [300.0, 400.0];
const LETTER: f32 = 10.0;
const LINE: f32 = 20.0;

// Words of four letters, as many as fit in each line.
#[derive(Default)]
struct Words(Vec<usize>);

impl Words {
    fn per_line(width: f32) -> usize {
        (((width / LETTER) as usize + 1) / 5).max(1)
    }
}

impl Measure for Words {
    fn width(&mut self, node: usize, room: AvailableWidth) -> f32 {
        let per_line = match room {
            AvailableWidth::MinContent => 1,
            AvailableWidth::MaxContent => self.0[node],
            AvailableWidth::Definite(width) => Self::per_line(width).min(self.0[node]),
        };
        (per_line * 5 - 1) as f32 * LETTER
    }

    fn height(&mut self, node: usize, width: f32) -> f32 {
        self.0[node].div_ceil(Self::per_line(width)) as f32 * LINE
    }

    fn baseline(&mut self, _: usize, _: f32) -> f32 {
        15.0
    }
}

struct Plan {
    style: Style,
    words: usize,
    children: Vec<Plan>,
}

fn plan(axis: Axis, children: Vec<Plan>) -> Plan {
    Plan {
        style: Style::new(axis),
        words: 0,
        children,
    }
}

fn row(children: Vec<Plan>) -> Plan {
    plan(Axis::Horizontal, children)
}

fn column(children: Vec<Plan>) -> Plan {
    plan(Axis::Vertical, children)
}

fn words(words: usize) -> Plan {
    Plan {
        words,
        ..row(Vec::new())
    }
}

fn boxed(width: f32, height: f32) -> Plan {
    let sized = row(Vec::new()).with(Side::Width, Length::Points(width));
    sized.with(Side::Height, Length::Points(height))
}

fn scroll(children: Vec<Plan>) -> Plan {
    let mut plan = column(children);
    plan.style.scrolls = Scrolls::Vertically;
    plan
}

impl Plan {
    fn with(mut self, side: Side, length: Length) -> Self {
        self.style.set(side, length);
        self
    }

    fn shrinking(mut self, factor: f32) -> Self {
        self.style.shrink = factor.into();
        self
    }

    fn plant(self, tree: &mut Tree, texts: &mut Words) -> usize {
        let node = texts.0.len();
        texts.0.push(self.words);
        tree.insert(node, self.style, self.words > 0);
        for child in self.children {
            let child = child.plant(tree, texts);
            tree.append(node, child);
        }
        node
    }

    // Where each box is in the one around it, from the outside in.
    fn laid_out(self) -> Vec<[f32; 4]> {
        let screen = self.with(Side::Width, Length::Fraction(1.0));
        let screen = screen.with(Side::Height, Length::Fraction(1.0));
        let (mut tree, mut texts) = (Tree::new(), Words::default());
        screen.plant(&mut tree, &mut texts);
        tree.compute(0, WINDOW, 1.0, &mut texts);
        (1..texts.0.len()).map(|node| tree.rect(node)).collect()
    }
}

fn widths(screen: Plan) -> Vec<f32> {
    let places = screen.laid_out().into_iter();
    places.map(|[_, _, width, _]| width).collect()
}

#[test]
fn a_long_text_leaves_room_for_what_is_beside_it() {
    let places = row(vec![words(10), boxed(50.0, 50.0)]).laid_out();
    assert_eq!(places, [[0.0, 0.0, 250.0, 400.0], [250.0, 0.0, 50.0, 50.0]]);
}

#[test]
fn a_column_of_texts_gives_way_in_a_row_as_a_text_does() {
    let titles = column(vec![words(10), words(2)]);
    let places = row(vec![titles, boxed(50.0, 50.0)]).laid_out();
    assert_eq!(places[0], [0.0, 0.0, 250.0, 400.0]);
    assert_eq!(places[1], [0.0, 0.0, 250.0, 40.0]);
    assert_eq!(places[3], [250.0, 0.0, 50.0, 50.0]);
}

#[test]
fn a_text_gets_no_narrower_than_its_longest_word() {
    let screen = row(vec![words(3), boxed(290.0, 50.0)]);
    assert_eq!(widths(screen), [4.0 * LETTER, 290.0]);
}

#[test]
fn a_size_in_points_is_kept() {
    let wide = row(vec![boxed(200.0, 50.0), boxed(200.0, 50.0)]);
    assert_eq!(widths(wide), [200.0, 200.0]);
    let places = column(vec![boxed(50.0, 300.0), boxed(50.0, 300.0)]).laid_out();
    assert_eq!([places[0][3], places[1][3]], [300.0, 300.0]);
}

#[test]
fn two_halves_make_room_for_the_gap_between_them() {
    let half = || row(Vec::new()).with(Side::Width, Length::Fraction(0.5));
    let halves = row(vec![half(), half()]).with(Side::ColumnGap, Length::Points(20.0));
    assert_eq!(widths(halves), [140.0, 140.0]);
}

#[test]
fn what_is_as_tall_as_its_parent_leaves_room_for_a_bar() {
    let content = scroll(vec![boxed(50.0, 900.0)]);
    let content = content.with(Side::Height, Length::Fraction(1.0));
    let places = column(vec![boxed(300.0, 50.0), content]).laid_out();
    assert_eq!(places[1], [0.0, 50.0, 300.0, 350.0]);
}

#[test]
fn what_scrolls_gets_the_room_that_the_rest_leaves() {
    let rows = scroll(vec![boxed(50.0, 900.0)]);
    let screen = column(vec![boxed(300.0, 50.0), rows, boxed(300.0, 30.0)]);
    let places = screen.laid_out();
    assert_eq!(places[1], [0.0, 50.0, 300.0, 320.0]);
    assert_eq!(places[2][3], 900.0, "what is in it is as tall as before");
    assert_eq!(places[3][1], 370.0);
}

#[test]
fn a_box_gets_lower_by_what_scrolls_in_it() {
    let rows = scroll(vec![boxed(50.0, 900.0)]);
    let inner = column(vec![words(3), rows]);
    let around = column(vec![row(vec![boxed(40.0, 60.0), inner])]);
    let places = column(vec![boxed(300.0, 50.0), around]).laid_out();
    let [around, row, inner, rows] = [1, 2, 4, 6].map(|at| places[at][3]);
    assert_eq!([around, row, inner], [350.0; 3]);
    assert_eq!(rows, 350.0 - LINE);
}

#[test]
fn a_part_of_a_row_that_scrolls_is_as_low_as_the_row() {
    let rows = scroll(vec![boxed(50.0, 900.0)]).with(Side::Height, Length::Fraction(1.0));
    let beside = row(vec![boxed(40.0, 60.0), rows]);
    let places = column(vec![boxed(300.0, 50.0), beside]).laid_out();
    assert_eq!([places[1][3], places[3][3]], [350.0; 2]);
}

#[test]
fn a_box_gets_no_lower_than_what_does_not_scroll_in_it() {
    let rows = scroll(vec![boxed(50.0, 900.0)]);
    let inner = column(vec![boxed(50.0, 120.0), rows]);
    let places = column(vec![boxed(300.0, 350.0), inner]).laid_out();
    assert_eq!(places[1][3], 120.0);
    assert_eq!(places[3][3], 0.0);
}

#[test]
fn a_box_with_nothing_that_scrolls_is_as_tall_as_before() {
    let inner = column(vec![words(10), boxed(50.0, 300.0)]);
    let places = column(vec![boxed(300.0, 350.0), inner]).laid_out();
    assert_eq!(places[1][3], 300.0 + 2.0 * LINE);
}

#[test]
fn what_is_in_a_box_that_scrolls_is_as_large_as_it_would_be() {
    let mut shelf = row(vec![words(10), words(10)]);
    shelf.style.scrolls = Scrolls::Horizontally;
    assert_eq!(widths(shelf), [49.0 * LETTER; 2]);
}

#[test]
fn a_box_that_says_how_much_it_shrinks_is_taken_at_its_word() {
    let stiff = words(10).shrinking(0.0);
    let screen = row(vec![stiff, boxed(50.0, 50.0)]);
    assert_eq!(widths(screen), [49.0 * LETTER, 50.0]);
    let soft = boxed(200.0, 50.0).shrinking(1.0);
    let screen = row(vec![soft, boxed(200.0, 50.0)]);
    assert_eq!(widths(screen), [100.0, 200.0]);
}
