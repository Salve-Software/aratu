//! A drawing in cells. One with nothing in it has no picture, and those that are all of one color have
//! one of a pixel, so that a way over the screen takes little memory.

use aratu_ui::canvas::{Canvas, Path};
use aratu_ui::images::draw;
use aratu_ui::{Image, Rect, Rgba};
use rustc_hash::FxHashMap;

use super::outline::{self, Frame, PAST_THE_EDGE, Run, Spot};
use super::{Ink, Shape};
use crate::look::Look;

// In points, of which eighths are whole pixels on all phones.
const SIDE: f64 = 96.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) struct Cell([i32; 2]);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Cells {
    low: [i32; 2],
    high: [i32; 2],
}

#[derive(Clone)]
pub(super) struct Part {
    first: Cell,
    count: i32,
    pub(super) image: Image,
    pub(super) frame: Rect,
}

impl PartialEq for Part {
    fn eq(&self, other: &Self) -> bool {
        self.key() == other.key()
    }
}

enum Outline {
    Line(Vec<Run>),
    Area(Vec<Spot>),
    Whole,
}

pub(super) struct Order {
    pub(super) look: Look,
    pub(super) cells: Cells,
    pub(super) made: Option<Cells>,
    pub(super) scale: f32,
    pub(super) place: fn(Image) -> Image,
}

impl Cell {
    pub(super) fn frame(self) -> Frame {
        Frame {
            low: self.0.map(|side| f64::from(side) * SIDE),
            high: self.0.map(|side| f64::from(side + 1) * SIDE),
        }
    }
}

impl Cells {
    pub(super) fn of(frame: Frame) -> Self {
        Self {
            low: frame.low.map(|side| (side / SIDE).floor() as i32),
            high: frame.high.map(|side| (side / SIDE).ceil() as i32),
        }
    }

    pub(super) fn that_touch(self, frame: Frame) -> Self {
        let touched = Self::of(frame);
        Self {
            low: [0, 1].map(|axis| self.low[axis].max(touched.low[axis])),
            high: [0, 1].map(|axis| self.high[axis].min(touched.high[axis])),
        }
    }

    pub(super) fn hold(self, other: Self) -> bool {
        let is_in =
            |axis: usize| self.low[axis] <= other.low[axis] && other.high[axis] <= self.high[axis];
        is_in(0) && is_in(1)
    }

    fn has(self, Cell(cell): Cell) -> bool {
        (0..2).all(|axis| (self.low[axis]..self.high[axis]).contains(&cell[axis]))
    }

    pub(super) fn frame(self) -> Frame {
        Frame {
            low: self.low.map(|side| f64::from(side) * SIDE),
            high: self.high.map(|side| f64::from(side) * SIDE),
        }
        .widened(PAST_THE_EDGE)
    }

    pub(super) fn rows(self) -> impl Iterator<Item = Self> {
        (self.low[1]..self.high[1]).map(move |row| Self {
            low: [self.low[0], row],
            high: [self.high[0], row + 1],
        })
    }

    pub(super) fn each(self) -> impl Iterator<Item = Cell> {
        let across = self.low[0]..self.high[0];
        let rows = self.low[1]..self.high[1];
        rows.flat_map(move |row| across.clone().map(move |column| Cell([column, row])))
    }
}

fn path(spots: &[Spot], from: Spot) -> Path {
    let near = |spot: &Spot| [0, 1].map(|axis| (spot[axis] - from[axis]) as f32);
    Path::line(spots.iter().map(near))
}

impl Outline {
    fn draw(&self, ink: &Ink, canvas: &mut Canvas, from: Spot) {
        match (self, ink) {
            (Self::Line(runs), Ink::Line(stroke, color)) => {
                for run in runs {
                    let mut stroke = stroke.clone();
                    stroke.dash_offset += run.gone_before as f32;
                    canvas.stroke(&path(&run.spots, from), stroke, *color);
                }
            }
            (Self::Area(spots), ink) => {
                canvas.fill(&path(spots, from), ink.color());
            }
            (_, ink) => {
                let [width, height] = canvas.size();
                canvas.fill(&Path::rect(Rect::new(0.0, 0.0, width, height)), ink.color());
            }
        }
    }

    fn frame(&self, reach: f64) -> Option<Frame> {
        match self {
            Self::Line(runs) => {
                let spots: Vec<Spot> = runs
                    .iter()
                    .flat_map(|run| run.spots.iter().copied())
                    .collect();
                Some(Frame::around(&spots, reach))
            }
            Self::Area(spots) => Some(Frame::around(spots, 1.0)),
            Self::Whole => None,
        }
    }
}

type Outlines<'a> = Vec<(&'a Shape, Outline)>;

fn outlines<'a>(shapes: &'a [Shape], order: &Order) -> FxHashMap<Cell, Outlines<'a>> {
    let mut by_cell: FxHashMap<Cell, Outlines<'a>> = FxHashMap::default();
    let is_new = |cell: &Cell| order.made.is_none_or(|made| !made.has(*cell));
    let mut add = |cell: Cell, shape, outline| {
        if is_new(&cell) {
            by_cell.entry(cell).or_default().push((shape, outline));
        }
    };
    for shape in shapes {
        if let Ink::Line(..) = &shape.ink {
            let runs = outline::line(&shape.points, order.look, shape.ink.reach(), order.cells);
            for (cell, runs) in runs {
                add(cell, shape, Outline::Line(runs));
            }
            continue;
        }
        for (cell, spots) in outline::area(&shape.points, order.look, order.cells) {
            let is_whole = outline::fills(&spots, cell.frame().widened(PAST_THE_EDGE));
            let outline = if is_whole {
                Outline::Whole
            } else {
                Outline::Area(spots)
            };
            add(cell, shape, outline);
        }
    }
    by_cell
}

fn is_clear(image: &Image) -> bool {
    image.pixels().iter().all(|channel| *channel == 0)
}

impl Part {
    pub(super) fn key(&self) -> (Cell, i32) {
        (self.first, self.count)
    }

    pub(super) fn is_in(&self, cells: Cells) -> bool {
        let Cell([column, row]) = self.first;
        (column..column + self.count).any(|column| cells.has(Cell([column, row])))
    }

    fn of_one_color(cell: Cell, outlines: &Outlines<'_>) -> Self {
        let [x, y] = cell.frame().low.map(|side| side as f32);
        let image = draw([1.0; 2], 1.0, |canvas| {
            for (shape, outline) in outlines {
                outline.draw(&shape.ink, canvas, [0.0; 2]);
            }
        });
        Self {
            first: cell,
            count: 1,
            image,
            frame: Rect::new(x, y, SIDE as f32, SIDE as f32),
        }
    }

    fn goes_on_as(&self, next: &Self) -> bool {
        let (Cell([column, row]), Cell(after)) = (self.first, next.first);
        let is_of_one_color = self.image.width() == 1;
        is_of_one_color && after == [column + self.count, row] && self.image == next.image
    }

    // Only as much of the cell as there is something in, in whole pixels.
    fn drawn(cell: Cell, outlines: &Outlines<'_>, order: &Order) -> Option<Self> {
        let (whole, scale) = (cell.frame(), f64::from(order.scale));
        let frames = outlines
            .iter()
            .map(|(shape, outline)| outline.frame(shape.ink.reach()));
        let frames = frames.map(|frame| frame.unwrap_or(whole));
        let around = frames
            .reduce(|one, other| Frame::around(&[one.low, one.high, other.low, other.high], 0.0))?;
        let pixel = |axis: usize, side: f64, whole_pixel: fn(f64) -> f64| {
            let side = side.clamp(whole.low[axis], whole.high[axis]);
            whole_pixel((side - whole.low[axis]) * scale) / scale
        };
        let low = [0, 1].map(|axis| pixel(axis, around.low[axis], f64::floor));
        let high = [0, 1].map(|axis| pixel(axis, around.high[axis], f64::ceil));
        let size = [0, 1].map(|axis| (high[axis] - low[axis]) as f32);
        if size[0] <= 0.0 || size[1] <= 0.0 {
            return None;
        }
        let from = [0, 1].map(|axis| whole.low[axis] + low[axis]);
        let image = draw(size, order.scale, |canvas| {
            for (shape, outline) in outlines {
                outline.draw(&shape.ink, canvas, from);
            }
        });
        let [x, y] = from.map(|side| side as f32);
        (!is_clear(&image)).then(|| Self {
            first: cell,
            count: 1,
            image: (order.place)(image),
            frame: Rect::new(x, y, size[0], size[1]),
        })
    }
}

pub(super) fn paint(shapes: &[Shape], order: &Order) -> Vec<Part> {
    let by_cell = outlines(shapes, order);
    let mut parts: Vec<Part> = Vec::new();
    for cell in order.cells.each() {
        let Some(outlines) = by_cell.get(&cell) else {
            continue;
        };
        if !outlines
            .iter()
            .all(|(_, outline)| matches!(outline, Outline::Whole))
        {
            parts.extend(Part::drawn(cell, outlines, order));
            continue;
        }
        let next = Part::of_one_color(cell, outlines);
        match parts.last_mut().filter(|last| last.goes_on_as(&next)) {
            Some(last) => {
                last.count += 1;
                last.frame.w += next.frame.w;
            }
            None => parts.push(next),
        }
    }
    parts
}

impl Ink {
    fn color(&self) -> Rgba {
        match self {
            Self::Line(_, color) | Self::Area(color) => *color,
        }
    }

    fn reach(&self) -> f64 {
        match self {
            Self::Line(stroke, _) => f64::from(stroke.reach()) + 1.0,
            Self::Area(_) => PAST_THE_EDGE,
        }
    }
}
