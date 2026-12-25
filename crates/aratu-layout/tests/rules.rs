use aratu_layout::{
    Align, AvailableWidth, Axis, Justify, Length, Measure, Scrolls, Side, Style, Tree,
};

const WINDOW: [f32; 2] = [300.0, 400.0];
const SCALE: f32 = 2.0;
const LETTER: f32 = 10.0;
const LINE: f32 = 20.0;

#[derive(Default)]
struct Letters {
    of: Vec<usize>,
    asked: usize,
}

impl Letters {
    fn in_a_line(&self, node: usize, width: f32) -> usize {
        ((width / LETTER) as usize).clamp(1, self.of[node].max(1))
    }
}

impl Measure for Letters {
    fn width(&mut self, node: usize, room: AvailableWidth) -> f32 {
        self.asked += 1;
        let letters = match room {
            AvailableWidth::MinContent => 1,
            AvailableWidth::MaxContent => self.of[node],
            AvailableWidth::Definite(width) => self.in_a_line(node, width),
        };
        LETTER * letters as f32
    }

    fn height(&mut self, node: usize, width: f32) -> f32 {
        self.asked += 1;
        LINE * self.of[node].div_ceil(self.in_a_line(node, width)) as f32
    }

    fn baseline(&mut self, _: usize, _: f32) -> f32 {
        LINE * 0.75
    }
}

struct Screen {
    tree: Tree,
    letters: Letters,
}

impl Screen {
    fn new(root: Style) -> Self {
        let mut screen = Self {
            tree: Tree::new(),
            letters: Letters::default(),
        };
        screen.insert(sized(root, WINDOW), 0);
        screen
    }

    fn insert(&mut self, style: Style, letters: usize) -> usize {
        let node = self.letters.of.len();
        self.letters.of.push(letters);
        self.tree.insert(node, style, letters > 0);
        node
    }

    fn add(&mut self, parent: usize, style: Style) -> usize {
        let node = self.insert(style, 0);
        self.tree.append(parent, node);
        node
    }

    fn text(&mut self, parent: usize, style: Style, letters: usize) -> usize {
        let node = self.insert(style, letters);
        self.tree.append(parent, node);
        node
    }

    fn lay_out(&mut self) -> usize {
        self.letters.asked = 0;
        self.tree.compute(0, WINDOW, SCALE, &mut self.letters);
        self.letters.asked
    }

    fn write(&mut self, node: usize, letters: usize) {
        self.letters.of[node] = letters;
        self.tree.mark_dirty(node);
    }
}

fn row() -> Style {
    Style::new(Axis::Horizontal)
}

fn column() -> Style {
    Style::new(Axis::Vertical)
}

fn with(mut style: Style, side: Side, length: Length) -> Style {
    style.set(side, length);
    style
}

fn sized(style: Style, [width, height]: [f32; 2]) -> Style {
    let style = with(style, Side::Width, Length::Points(width));
    with(style, Side::Height, Length::Points(height))
}

#[test]
fn children_that_grow_share_the_room_that_is_left() {
    let mut screen = Screen::new(Style {
        gaps: [10.0; 2],
        ..row()
    });
    let fixed = screen.add(0, sized(row(), [50.0, 30.0]));
    let one = screen.add(0, Style { grow: 1.0, ..row() });
    let three = screen.add(0, Style { grow: 3.0, ..row() });
    screen.lay_out();
    assert_eq!(screen.tree.rect(fixed), [0.0, 0.0, 50.0, 30.0]);
    assert_eq!(screen.tree.rect(one), [60.0, 0.0, 57.5, 400.0]);
    assert_eq!(screen.tree.rect(three), [127.5, 0.0, 172.5, 400.0]);
}

#[test]
fn a_text_that_shrinks_wraps_in_a_row_that_is_centered() {
    let mut screen = Screen::new(Style {
        align: Align::Center,
        ..column()
    });
    let centered = screen.add(0, row());
    let icon = screen.add(centered, sized(row(), [40.0, 40.0]));
    let shrinks = Style {
        shrink: 1.0,
        ..column()
    };
    let text = screen.text(centered, shrinks, 50);
    screen.lay_out();
    assert_eq!(screen.tree.rect(centered), [0.0, 0.0, 300.0, 40.0]);
    assert_eq!(screen.tree.rect(icon), [0.0, 0.0, 40.0, 40.0]);
    assert_eq!(screen.tree.rect(text), [40.0, 0.0, 260.0, 40.0]);
}

#[test]
fn a_ratio_gives_the_side_that_is_not_set() {
    let mut screen = Screen::new(column());
    let ratio = 2.0;
    let wide = screen.add(0, Style { ratio, ..row() });
    let style = with(row(), Side::Height, Length::Points(40.0));
    let tall = screen.add(0, Style { ratio, ..style });
    let start = Some(Align::Start);
    let align_self = start;
    let style = Style {
        align_self,
        ..style
    };
    let free = screen.add(0, Style { ratio, ..style });
    screen.lay_out();
    assert_eq!(screen.tree.rect(wide), [0.0, 0.0, 300.0, 150.0]);
    assert_eq!(screen.tree.rect(tall), [0.0, 150.0, 300.0, 40.0]);
    assert_eq!(screen.tree.rect(free), [0.0, 190.0, 80.0, 40.0]);
}

#[test]
fn a_column_that_wraps_goes_on_beside_itself() {
    let mut screen = Screen::new(Style {
        wraps: true,
        align: Align::Start,
        ..column()
    });
    let boxes = [150.0; 3].map(|height| screen.add(0, sized(row(), [60.0, height])));
    screen.lay_out();
    let places = boxes.map(|node| screen.tree.rect(node));
    assert_eq!(places[1], [0.0, 150.0, 60.0, 150.0]);
    assert_eq!(places[2], [150.0, 0.0, 60.0, 150.0]);
}

#[test]
fn a_row_that_scrolls_keeps_to_the_room_there_is() {
    let mut screen = Screen::new(Style {
        align: Align::Start,
        ..column()
    });
    let style = Style {
        scrolls: Scrolls::Horizontally,
        shrink: 1.0,
        ..row()
    };
    let carousel = screen.add(0, style);
    let cards = [200.0; 4].map(|width| screen.add(carousel, sized(row(), [width, 90.0])));
    screen.lay_out();
    assert_eq!(screen.tree.rect(carousel), [0.0, 0.0, 300.0, 90.0]);
    assert_eq!(screen.tree.rect(cards[3]), [600.0, 0.0, 200.0, 90.0]);
}

#[test]
fn a_box_out_of_the_flow_goes_by_its_insets() {
    let mut screen = Screen::new(column());
    let absolute = Style {
        absolute: true,
        ..row()
    };
    let style = with(absolute, Side::Right, Length::Points(10.0));
    let style = with(style, Side::Bottom, Length::Fraction(0.25));
    let badge = screen.add(0, sized(style, [20.0, 30.0]));
    let style = with(absolute, Side::Left, Length::Points(5.0));
    let style = with(style, Side::Right, Length::Points(15.0));
    let bar = screen.add(0, with(style, Side::Height, Length::Points(8.0)));
    let after = screen.add(0, sized(row(), [10.0, 10.0]));
    screen.lay_out();
    assert_eq!(screen.tree.rect(badge), [270.0, 270.0, 20.0, 30.0]);
    assert_eq!(screen.tree.rect(bar), [5.0, 0.0, 280.0, 8.0]);
    assert_eq!(screen.tree.rect(after), [0.0, 0.0, 10.0, 10.0]);
}

#[test]
fn a_hidden_box_leaves_no_room_and_has_no_size() {
    let mut screen = Screen::new(Style {
        gaps: [10.0; 2],
        ..column()
    });
    let hidden = screen.add(0, sized(column(), [50.0, 50.0]));
    let inside = screen.text(hidden, column(), 3);
    let after = screen.text(0, column(), 3);
    screen.lay_out();
    assert_eq!(screen.tree.rect(after), [0.0, 60.0, 300.0, 20.0]);
    let style = screen.tree.style(hidden);
    let gone = Style {
        hidden: true,
        ..style
    };
    screen.tree.restyle(hidden, gone);
    screen.lay_out();
    assert_eq!(screen.tree.rect(after), [0.0, 0.0, 300.0, 20.0]);
    assert_eq!(screen.tree.rect(hidden), [0.0; 4]);
    assert_eq!(screen.tree.rect(inside), [0.0; 4]);
    screen.tree.restyle(hidden, style);
    screen.lay_out();
    assert_eq!(screen.tree.rect(inside), [0.0, 0.0, 50.0, 20.0]);
}

#[test]
fn a_hidden_root_has_no_size_until_it_shows() {
    let mut screen = Screen::new(Style {
        hidden: true,
        ..column()
    });
    let text = screen.text(0, column(), 3);
    assert_eq!(screen.lay_out(), 0);
    assert_eq!(screen.tree.rect(text), [0.0; 4]);
    let style = screen.tree.style(0);
    let hidden = false;
    screen.tree.restyle(0, Style { hidden, ..style });
    screen.lay_out();
    assert_eq!(screen.tree.rect(text), [0.0, 0.0, 300.0, 20.0]);
}

#[test]
fn a_part_of_a_parent_as_wide_as_its_content_is_of_the_width_it_ends_with() {
    let mut screen = Screen::new(Style {
        align: Align::Start,
        ..column()
    });
    let card = screen.add(0, column());
    screen.text(card, column(), 12);
    let half = with(column(), Side::Width, Length::Fraction(0.5));
    let half = screen.text(card, half, 8);
    let after = screen.text(card, column(), 1);
    screen.lay_out();
    assert_eq!(screen.tree.rect(card), [0.0, 0.0, 120.0, 80.0]);
    assert_eq!(screen.tree.rect(half), [0.0, 20.0, 60.0, 40.0]);
    assert_eq!(screen.tree.rect(after), [0.0, 60.0, 120.0, 20.0]);
}

#[test]
fn a_stretched_box_is_not_less_than_its_padding() {
    let mut screen = Screen::new(column());
    let narrow = screen.add(0, sized(column(), [10.0, 50.0]));
    let padded = Style {
        padding: [20.0, 0.0, 15.0, 0.0],
        ..column()
    };
    let padded = screen.add(narrow, padded);
    screen.lay_out();
    assert_eq!(screen.tree.rect(padded), [0.0, 0.0, 35.0, 0.0]);
}

#[test]
fn texts_that_share_a_row_may_sit_on_one_baseline() {
    let mut screen = Screen::new(Style {
        align: Align::Baseline,
        ..row()
    });
    let padding = [0.0, 12.0, 0.0, 0.0];
    let low = screen.text(
        0,
        Style {
            padding,
            ..column()
        },
        2,
    );
    let high = screen.text(0, column(), 2);
    screen.lay_out();
    assert_eq!(screen.tree.rect(low), [0.0, 0.0, 20.0, 32.0]);
    assert_eq!(screen.tree.rect(high), [20.0, 12.0, 20.0, 20.0]);
}

#[test]
fn what_is_left_between_children_goes_where_the_parent_says() {
    let mut screen = Screen::new(row());
    let boxes = [0; 3].map(|_| screen.add(0, sized(row(), [50.0, 10.0])));
    for (justify, places) in [
        (Justify::Start, [0.0, 50.0, 100.0]),
        (Justify::Center, [75.0, 125.0, 175.0]),
        (Justify::End, [150.0, 200.0, 250.0]),
        (Justify::Between, [0.0, 125.0, 250.0]),
        (Justify::Around, [25.0, 125.0, 225.0]),
        (Justify::Evenly, [37.5, 125.0, 212.5]),
    ] {
        let style = screen.tree.style(0);
        screen.tree.restyle(0, Style { justify, ..style });
        screen.lay_out();
        let placed = boxes.map(|node| screen.tree.rect(node)[0]);
        assert_eq!(placed, places, "{justify:?}");
    }
}

#[test]
fn a_box_taken_out_keeps_the_place_it_had() {
    let mut screen = Screen::new(column());
    let first = screen.text(0, column(), 2);
    let leaves = screen.text(0, column(), 2);
    let last = screen.text(0, column(), 2);
    screen.lay_out();
    screen.tree.detach(leaves);
    screen.lay_out();
    assert_eq!(screen.tree.rect(first), [0.0, 0.0, 300.0, 20.0]);
    assert_eq!(screen.tree.rect(leaves), [0.0, 20.0, 300.0, 20.0]);
    assert_eq!(screen.tree.rect(last), [0.0, 20.0, 300.0, 20.0]);
    assert_eq!(screen.tree.parent(leaves), None);
    assert!(screen.tree.children(0).eq([first, last]));
}

fn list(cards: usize) -> (Screen, Vec<usize>) {
    let mut screen = Screen::new(Style {
        scrolls: Scrolls::Vertically,
        ..column()
    });
    let texts = (0..cards)
        .map(|_| {
            let card = screen.add(
                0,
                Style {
                    gaps: [4.0; 2],
                    ..column()
                },
            );
            let title = screen.add(card, row());
            screen.text(title, column(), 5);
            screen.text(card, column(), 40)
        })
        .collect();
    (screen, texts)
}

#[test]
fn nothing_is_measured_where_nothing_changed() {
    let (mut screen, _) = list(20);
    assert!(screen.lay_out() > 0);
    assert_eq!(screen.lay_out(), 0);
}

#[test]
fn a_text_that_changes_measures_no_other_text() {
    let (mut screen, texts) = list(1_000);
    screen.lay_out();
    let below = screen.tree.rect(1 + 4 * 501);
    screen.write(texts[500], 41);
    assert_eq!(screen.lay_out(), 1);
    assert_eq!(screen.tree.rect(1 + 4 * 501), below);
    screen.write(texts[500], 70);
    assert_eq!(screen.lay_out(), 1);
    assert_eq!(screen.tree.rect(1 + 4 * 501)[1], below[1] + LINE);
}

#[test]
fn a_new_child_measures_only_itself() {
    let (mut screen, _) = list(1_000);
    screen.lay_out();
    let text = screen.text(0, column(), 40);
    assert_eq!(screen.lay_out(), 1);
    assert_eq!(screen.tree.rect(text)[3], 2.0 * LINE);
}

#[test]
fn a_slot_used_again_knows_nothing_of_the_box_that_had_it() {
    let mut screen = Screen::new(column());
    let wide = screen.text(0, column(), 40);
    let after = screen.text(0, column(), 2);
    screen.lay_out();
    screen.tree.detach(wide);
    screen.tree.remove(wide);
    screen.letters.of[wide] = 3;
    screen.tree.insert(wide, column(), true);
    screen.tree.append(0, wide);
    screen.lay_out();
    assert_eq!(screen.tree.rect(after), [0.0, 0.0, 300.0, 20.0]);
    assert_eq!(screen.tree.rect(wide), [0.0, 20.0, 300.0, 20.0]);
    assert!(screen.tree.children(0).eq([after, wide]));
}

#[test]
fn a_reversed_row_starts_at_its_other_end() {
    let mut screen = Screen::new(Style {
        reversed: true,
        gaps: [10.0; 2],
        padding: [1.0, 2.0, 3.0, 4.0],
        ..row()
    });
    let first = screen.add(0, sized(row(), [50.0, 30.0]));
    let apart = with(
        sized(row(), [50.0, 30.0]),
        Side::MarginLeft,
        Length::Points(5.0),
    );
    let second = screen.add(0, apart);
    let third = screen.add(0, sized(row(), [20.0, 30.0]));
    screen.lay_out();
    assert_eq!(screen.tree.rect(first), [247.0, 2.0, 50.0, 30.0]);
    assert_eq!(screen.tree.rect(second), [187.0, 2.0, 50.0, 30.0]);
    assert_eq!(screen.tree.rect(third), [152.0, 2.0, 20.0, 30.0]);
}

#[test]
fn gaps_between_lines_are_apart_from_those_in_a_line() {
    let mut screen = Screen::new(column());
    let grid = screen.add(
        0,
        Style {
            wraps: true,
            align: Align::Start,
            gaps: [20.0, 6.0],
            ..with(row(), Side::Width, Length::Points(130.0))
        },
    );
    let boxes = [50.0; 3].map(|width| screen.add(grid, sized(row(), [width, 30.0])));
    screen.lay_out();
    assert_eq!(screen.tree.rect(grid)[3], 66.0);
    assert_eq!(screen.tree.rect(boxes[1])[..2], [70.0, 0.0]);
    assert_eq!(screen.tree.rect(boxes[2])[..2], [0.0, 36.0]);
}

#[test]
fn what_is_only_linked_is_taken_out_before_it_has_a_parent() {
    let mut tree = Tree::new();
    for node in 0..5 {
        tree.insert(node, Style::default(), false);
    }
    for [before, after] in [[1, 2], [2, 3], [3, 4]] {
        tree.link(before, after);
    }
    tree.detach(2);
    tree.adopt(0, [1, 4]);
    assert_eq!(tree.children(0).collect::<Vec<_>>(), [1, 3, 4]);
    assert_eq!((tree.parent(2), tree.next_sibling(2)), (None, None));
}
