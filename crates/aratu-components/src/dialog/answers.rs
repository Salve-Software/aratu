//! Where the buttons of a dialog go: two side by side if each has its label in one line there, and
//! any others one below the other, with the last one on top.

use aratu_ui::arrange::{Arrange, Child, Children, Extent, Room, Size};

const GAP: f32 = 10.0;

#[derive(Debug)]
pub(super) struct Answers;

impl Answers {
    fn frames(width: f32, children: &mut Children<'_>) -> Vec<(Child, [f32; 4])> {
        let answers = children.all();
        let half = (width - GAP) / 2.0;
        let widths = answers
            .iter()
            .map(|answer| children.size(*answer, Room::FREE).width);
        let widest = widths.collect::<Vec<_>>().into_iter().fold(0.0, f32::max);
        if answers.len() == 2 && widest <= half {
            let tallest = Self::tallest(&answers, half, children);
            let places = [0.0, half + GAP].map(|x| [x, 0.0, half, tallest]);
            return answers.into_iter().zip(places).collect();
        }
        let mut y = 0.0;
        let below = answers.into_iter().rev().map(|answer| {
            let height = children.size(answer, Room::of_width(width)).height;
            let frame = [0.0, y, width, height];
            y += height + GAP;
            (answer, frame)
        });
        below.collect()
    }

    fn tallest(answers: &[Child], width: f32, children: &mut Children<'_>) -> f32 {
        let heights = answers
            .iter()
            .map(|answer| children.size(*answer, Room::of_width(width)).height);
        heights.fold(0.0, f32::max)
    }
}

impl Arrange for Answers {
    fn size(&self, room: Room, children: &mut Children<'_>) -> Size {
        let width = match room.width() {
            Extent::Exact(width) | Extent::AtMost(width) => width,
            Extent::Least | Extent::Free => {
                let answers = children.all().into_iter();
                let widths = answers.map(|answer| children.size(answer, Room::FREE).width);
                widths.fold(0.0, f32::max)
            }
        };
        let ends = Self::frames(width, children)
            .into_iter()
            .map(|(_, [_, y, _, height])| y + height);
        Size::new(width, ends.fold(0.0, f32::max))
    }

    fn place(&self, _: Room, size: Size, children: &mut Children<'_>) {
        for (answer, frame) in Self::frames(size.width, children) {
            children.place(answer, frame);
        }
    }
}
