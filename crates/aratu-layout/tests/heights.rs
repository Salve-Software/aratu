//! A column that only gets taller or lower.

use aratu_layout::{AvailableWidth, Axis, Justify, Length, Measure, Scrolls, Side, Style, Tree};

const ROOT: usize = 0;
const PAGE: usize = 1;
const FIRST: usize = 2;

#[derive(Default)]
struct Counting {
    asked: usize,
}

impl Measure for Counting {
    fn width(&mut self, _: usize, _: AvailableWidth) -> f32 {
        self.asked += 1;
        40.0
    }

    fn height(&mut self, _: usize, _: f32) -> f32 {
        self.asked += 1;
        10.0
    }

    fn baseline(&mut self, _: usize, _: f32) -> f32 {
        8.0
    }
}

fn sized(side: Side, length: Length) -> Style {
    let mut style = Style::new(Axis::Vertical);
    style.set(side, length);
    style
}

fn page() -> Style {
    let mut page = Style::new(Axis::Vertical);
    page.scrolls = Scrolls::Vertically;
    page.grow = 1.0;
    page
}

// A window with a page of texts in it, and one more child that has a style of its own.
struct Screen {
    tree: Tree,
    texts: Counting,
    last: usize,
}

impl Screen {
    fn new(page: Style, last: Style) -> Self {
        let mut tree = Tree::new();
        let mut root = sized(Side::Width, Length::Fraction(1.0));
        root.set(Side::Height, Length::Fraction(1.0));
        tree.insert(ROOT, root, false);
        tree.insert(PAGE, page, false);
        tree.append(ROOT, PAGE);
        for text in FIRST..FIRST + 3 {
            tree.insert(text, Style::new(Axis::Vertical), true);
            tree.append(PAGE, text);
        }
        let last_node = FIRST + 3;
        tree.insert(last_node, last, false);
        tree.append(PAGE, last_node);
        Self {
            tree,
            texts: Counting::default(),
            last: last_node,
        }
    }

    fn lay_out(&mut self, height: f32) {
        (self.tree).compute(ROOT, [100.0, height], 1.0, &mut self.texts);
    }

    fn place_of_last(&mut self, height: f32) -> [f32; 4] {
        self.lay_out(height);
        self.tree.rect(self.last)
    }
}

#[test]
fn what_scrolls_in_it_is_neither_moved_nor_measured_again() {
    let mut screen = Screen::new(page(), sized(Side::Height, Length::Points(20.0)));
    screen.lay_out(300.0);
    let asked = screen.texts.asked;
    for height in [200.0, 25.0, 400.0] {
        assert_eq!(screen.place_of_last(height), [0.0, 30.0, 100.0, 20.0]);
        assert_eq!(screen.tree.rect(PAGE)[3], height);
        assert!(screen.tree.is_the_same_at_any_height(PAGE));
    }
    assert_eq!(screen.texts.asked, asked);
}

#[test]
fn a_change_of_its_width_is_laid_out() {
    let mut screen = Screen::new(page(), sized(Side::Height, Length::Points(20.0)));
    screen.lay_out(300.0);
    screen.lay_out(200.0);
    (screen.tree).compute(ROOT, [70.0, 100.0], 1.0, &mut screen.texts);
    assert_eq!(screen.tree.rect(screen.last), [0.0, 30.0, 70.0, 20.0]);
    assert!(!screen.tree.is_the_same_at_any_height(PAGE));
}

#[test]
fn a_child_that_goes_by_its_height_follows_it() {
    let half = Length::Fraction(0.5);
    let mut growing = Style::new(Axis::Vertical);
    growing.grow = 1.0;
    let mut under = sized(Side::Height, Length::Points(20.0));
    under.set(Side::MarginTop, Length::Auto);
    let mut at_the_bottom = sized(Side::Height, Length::Points(20.0));
    at_the_bottom.absolute = true;
    at_the_bottom.set(Side::Bottom, Length::Points(0.0));
    let mut below_the_middle = sized(Side::Height, Length::Points(20.0));
    below_the_middle.absolute = true;
    below_the_middle.set(Side::Top, half);
    for (last, places) in [
        (sized(Side::Height, half), [[30.0, 100.0], [30.0, 50.0]]),
        (sized(Side::MinHeight, half), [[30.0, 100.0], [30.0, 50.0]]),
        (sized(Side::Basis, half), [[30.0, 100.0], [30.0, 50.0]]),
        (growing, [[30.0, 170.0], [30.0, 70.0]]),
        (under, [[180.0, 20.0], [80.0, 20.0]]),
        (at_the_bottom, [[180.0, 20.0], [80.0, 20.0]]),
        (below_the_middle, [[100.0, 20.0], [50.0, 20.0]]),
    ] {
        let mut screen = Screen::new(page(), last);
        for (height, place) in [200.0, 100.0, 200.0].into_iter().zip(places.iter().cycle()) {
            let [_, y, _, h] = screen.place_of_last(height);
            assert_eq!([y, h], *place, "{last:?} at {height}");
        }
    }
}

#[test]
fn a_column_that_does_not_start_at_the_top_moves_what_is_in_it() {
    let mut centered = page();
    centered.justify = Justify::Center;
    let mut reversed = page();
    reversed.reversed = true;
    for (page, tops) in [(centered, [105.0, 55.0]), (reversed, [150.0, 50.0])] {
        let mut screen = Screen::new(page, sized(Side::Height, Length::Points(20.0)));
        let tops_now = [200.0, 100.0].map(|height| screen.place_of_last(height)[1]);
        assert_eq!(tops_now, tops);
    }
}

#[test]
fn a_child_that_begins_to_go_by_its_height_follows_it_from_then_on() {
    let still = sized(Side::Height, Length::Points(20.0));
    let mut screen = Screen::new(page(), still);
    screen.lay_out(200.0);
    screen.lay_out(100.0);
    screen
        .tree
        .restyle(screen.last, sized(Side::Height, Length::Fraction(0.5)));
    assert_eq!(screen.place_of_last(100.0)[3], 50.0);
    assert_eq!(screen.place_of_last(300.0)[3], 150.0);
    screen.tree.restyle(screen.last, still);
    assert_eq!(screen.place_of_last(100.0)[3], 20.0);
    assert_eq!(screen.place_of_last(300.0)[3], 20.0);
}
