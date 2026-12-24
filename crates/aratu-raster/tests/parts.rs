//! Runs the conformance tests with each frame made of small parts, drawn one by one.

use aratu_raster::{Area, Bitmap, Content, Part, Raster, Surface};
use aratu_render::conformance::{Screenshot, TestBackend};
use aratu_render::{SyncStats, Viewport, conformance_tests};
use aratu_scene::{Placement, Rgba, Scene};

const SIDES: [u32; 2] = [23, 17];

struct PartStage {
    raster: Raster,
    viewport: Viewport,
}

impl PartStage {
    fn draw_part(&mut self, layers: &[(u32, Placement)], clear: Rgba, area: &Area) -> Bitmap {
        let mut bitmap = Bitmap::new(area.size()[0], area.size()[1]);
        let part = Part {
            layers,
            clear,
            corner: area.origin(),
            area: area.clone(),
        };
        self.raster.draw_parts([(&mut bitmap, &part)]);
        expect_content(&self.raster.content(&part), &bitmap, area, clear);
        bitmap
    }
}

fn expect_content(content: &Content, drawn: &Bitmap, area: &Area, clear: Rgba) {
    let width = area.size()[0] as usize;
    for (at, texel) in drawn.as_bytes().chunks_exact(4).enumerate() {
        let [x, y] = [at % width, at / width].map(|side| side as i32);
        let [x, y] = [x + area.across.start, y + area.down.start];
        match content {
            Content::Nothing => assert_eq!(texel, [0; 4], "nothing at ({x}, {y})"),
            Content::Plain(Rgba([r, g, b, a])) => {
                let expected = [*r, *g, *b].map(|side| f32::from(side) * f32::from(*a) / 255.0);
                let expected = [expected[0], expected[1], expected[2], f32::from(*a)];
                let is_near = |(shown, there): (&u8, f32)| (f32::from(*shown) - there).abs() <= 1.0;
                let is_same = texel.iter().zip(expected).all(is_near);
                assert!(is_same, "{texel:?} for {expected:?} at ({x}, {y})");
            }
            Content::Painted {
                area: painted,
                is_opaque,
            } => {
                assert!(!is_opaque || texel[3] == u8::MAX, "{texel:?} at ({x}, {y})");
                let is_in = painted.across.contains(&x) && painted.down.contains(&y);
                let is_clear = clear == Rgba::TRANSPARENT && texel == [0; 4];
                assert!(
                    is_in || is_clear,
                    "{texel:?} at ({x}, {y}), past {painted:?}"
                );
            }
        }
    }
}

impl TestBackend for PartStage {
    const COUNTS_UPLOADS: bool = false;

    fn open(width: u32, height: u32, scale: f32) -> Option<Self> {
        Some(Self {
            raster: Raster::default(),
            viewport: Viewport {
                width,
                height,
                scale,
            },
        })
    }

    fn sync(&mut self, scene: &mut Scene) -> SyncStats {
        self.raster.sync(scene, self.viewport);
        SyncStats::default()
    }

    fn screenshot(&mut self, clear: Rgba) -> Screenshot {
        let Viewport { width, height, .. } = self.viewport;
        self.raster.advance_tracks(std::time::Instant::now());
        let layers: Vec<(u32, Placement)> = self.raster.layers().collect();
        let whole = Area::new([0, 0], [width, height]);
        let mut frame = Bitmap::new(width, height);
        for y in (0..height).step_by(SIDES[1] as usize) {
            for x in (0..width).step_by(SIDES[0] as usize) {
                let area = Area::new([x as i32, y as i32], SIDES).within(&whole);
                self.draw_part(&layers, Rgba::TRANSPARENT, &area);
                let mut part = self.draw_part(&layers, clear, &area);
                let across = area.size()[0] as usize;
                let rows = part.pixels().chunks_exact(across);
                for (y, row) in area.down.clone().zip(rows) {
                    let first = y as usize * width as usize + x as usize;
                    frame.pixels()[first..first + across].copy_from_slice(row);
                }
            }
        }
        Screenshot {
            pixels: frame.as_bytes().to_vec(),
            width,
            draw_calls: 0,
        }
    }

    fn set_hole(&mut self, view: u32, open: bool) {
        self.raster.set_hole(view, open);
    }
}

conformance_tests!(PartStage);
conformance_tests!(glyphs PartStage);
conformance_tests!(images PartStage);
