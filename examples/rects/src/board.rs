//! A square board of colored rectangles.

use aratu_scene::{LayerId, QuadId, QuadStyle, Rect, Rgba, Scene};

const CELL: f32 = 24.0;
const GAP: f32 = 4.0;
const RADIUS: f32 = 5.0;
const SATURATION: f32 = 0.70;
const LIGHTNESS: f32 = 0.58;
const LIFTED: QuadStyle = QuadStyle::fill(Rgba::WHITE).border(2.0, Rgba::hex(0xf97316));

/// The rectangles, in one layer, and the layer above for the one being dragged.
pub struct Board {
    layer: LayerId,
    overlay: LayerId,
    columns: usize,
    quads: Vec<QuadId>,
}

pub(crate) struct LiftedQuad {
    quad: QuadId,
    index: usize,
    style: QuadStyle,
    grab: [f32; 2],
}

impl Board {
    pub fn new(scene: &mut Scene, count: usize) -> Self {
        let layer = scene.push_layer();
        let overlay = scene.push_layer();
        let columns = (count as f64).sqrt().ceil().max(1.0) as usize;
        let quads = (0..count).map(|index| {
            let (column, row) = (index % columns, index / columns);
            let quads = &mut scene[layer].quads;
            quads.insert(cell_rect(column, row), cell_style(column, row))
        });
        Self {
            layer,
            overlay,
            columns,
            quads: quads.collect(),
        }
    }

    pub(crate) fn pan(&self, scene: &mut Scene, dx: f32, dy: f32) {
        let [x, y] = scene[self.layer].offset();
        scene[self.layer].set_offset([x + dx, y + dy]);
    }

    pub(crate) fn lift(&self, scene: &mut Scene, x: f32, y: f32) -> Option<LiftedQuad> {
        let hit = scene.hit_test(x, y)?;
        if hit.layer != self.layer {
            return None;
        }
        let index = self.quads.iter().position(|quad| *quad == hit.quad)?;
        let [dx, dy] = scene[self.layer].offset();
        let (rect, style) = scene[self.layer].quads.remove(hit.quad)?;
        let rect = rect.at(rect.x + dx, rect.y + dy);
        let quads = &mut scene[self.overlay].quads;
        Some(LiftedQuad {
            quad: quads.insert(rect, LIFTED.radius(RADIUS)),
            index,
            style,
            grab: [x - rect.x, y - rect.y],
        })
    }

    pub(crate) fn drag(&self, scene: &mut Scene, lifted: &LiftedQuad, x: f32, y: f32) {
        let [grab_x, grab_y] = lifted.grab;
        let quads = &mut scene[self.overlay].quads;
        quads.set_position(lifted.quad, x - grab_x, y - grab_y);
    }

    pub(crate) fn release(&mut self, scene: &mut Scene, lifted: LiftedQuad) {
        let Some((rect, _)) = scene[self.overlay].quads.remove(lifted.quad) else {
            return;
        };
        let [dx, dy] = scene[self.layer].offset();
        let rect = rect.at(rect.x - dx, rect.y - dy);
        self.quads[lifted.index] = scene[self.layer].quads.insert(rect, lifted.style);
    }

    pub(crate) fn sway(&self, scene: &mut Scene, seconds: f32) {
        let reach = -300.0;
        scene[self.layer].set_offset([
            reach * (1.0 + (seconds * 0.9).sin()),
            reach * (1.0 + (seconds * 0.7).cos()),
        ]);
    }

    pub(crate) fn wobble(&self, scene: &mut Scene, count: usize, seconds: f32) {
        for (index, quad) in self.quads.iter().take(count).enumerate() {
            let rest = cell_rect(index % self.columns, index / self.columns);
            let phase = seconds * 3.0 + index as f32;
            let (x, y) = (rest.x + 3.0 * phase.sin(), rest.y + 3.0 * phase.cos());
            scene[self.layer].quads.set_position(*quad, x, y);
        }
    }

    pub(crate) fn orbit(&self, scene: &mut Scene, orbiter: &mut Option<QuadId>, rect: Rect) {
        let quads = &mut scene[self.overlay].quads;
        match orbiter {
            Some(quad) => {
                quads.set_rect(*quad, rect);
            }
            None => *orbiter = Some(quads.insert(rect, LIFTED.radius(14.0))),
        }
    }
}

fn cell_rect(column: usize, row: usize) -> Rect {
    let [x, y] = [column, row].map(|cell| cell as f32 * CELL + GAP / 2.0);
    Rect::new(x, y, CELL - GAP, CELL - GAP)
}

fn cell_style(column: usize, row: usize) -> QuadStyle {
    let color = color_of_hue((column as f32 * 2.3 + row as f32 * 4.1) % 360.0);
    let style = QuadStyle::fill(color).radius(RADIUS);
    if (column + row).is_multiple_of(7) {
        style.border(1.5, Rgba::new(255, 255, 255, 200))
    } else {
        style
    }
}

fn color_of_hue(degrees: f32) -> Rgba {
    let chroma = (1.0 - (2.0 * LIGHTNESS - 1.0).abs()) * SATURATION;
    let sector = degrees / 60.0;
    let second = chroma * (1.0 - (sector % 2.0 - 1.0).abs());
    let (red, green, blue) = match sector as u32 {
        0 => (chroma, second, 0.0),
        1 => (second, chroma, 0.0),
        2 => (0.0, chroma, second),
        3 => (0.0, second, chroma),
        4 => (second, 0.0, chroma),
        _ => (chroma, 0.0, second),
    };
    let base = LIGHTNESS - chroma / 2.0;
    let byte = |channel: f32| ((channel + base) * 255.0).round() as u8;
    Rgba::rgb(byte(red), byte(green), byte(blue))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lifted_quad_follows_the_pointer_and_stays_where_it_is_released() {
        let mut scene = Scene::new();
        let mut board = Board::new(&mut scene, 100);
        board.pan(&mut scene, 10.0, 0.0);
        let lifted = board.lift(&mut scene, 20.0, 10.0).expect("a quad");
        board.drag(&mut scene, &lifted, 520.0, 410.0);
        board.release(&mut scene, lifted);
        assert_eq!(scene[board.overlay].quads.len(), 0);
        assert!(board.lift(&mut scene, 20.0, 10.0).is_none());
        assert!(board.lift(&mut scene, 520.0, 410.0).is_some());
    }
}
