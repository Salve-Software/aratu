//! What a picture is drawn on: an image, or the rows of a file, of which only some are in the memory.

use std::io::{self, Write};

use aratu_image::write_png;
use aratu_raster::{Area, Bitmap, Paper, Part, Raster};
use aratu_render::Viewport;
use aratu_scene::{Rect, Rgba, Scene};

use crate::{Image, clock};

const ROWS: u32 = 256;

pub(super) struct Sheet {
    raster: Raster,
    size: [u32; 2],
    background: Rgba,
}

impl Sheet {
    pub(super) fn new(scene: &mut Scene, (frame, scale): (Rect, f32), background: Rgba) -> Self {
        let size = [frame.w, frame.h].map(|side| ((side * scale).round() as u32).max(1));
        let viewport = Viewport {
            width: size[0],
            height: size[1],
            scale,
        };
        let mut raster = Raster::default();
        raster.sync_at(scene, viewport, clock::now());
        Self {
            raster,
            size,
            background,
        }
    }

    pub(super) fn image(mut self) -> Image {
        let [width, height] = self.size;
        let mut paper = Paper::new(width, height);
        let now = clock::now();
        self.raster.draw_at(&mut paper, self.background, now);
        paper.into_image()
    }

    pub(super) fn write_png(mut self, file: impl Write) -> io::Result<()> {
        let [width, height] = self.size;
        self.raster.advance_tracks(clock::now());
        let layers: Vec<_> = self.raster.layers().collect();
        let mut strip = Bitmap::new(width, ROWS.min(height));
        write_png(file, self.size, |rows| {
            for top in (0..height).step_by(ROWS as usize) {
                let corner = [0, top as i32];
                let high = ROWS.min(height - top);
                let part = Part {
                    layers: &layers,
                    clear: self.background,
                    over: None,
                    corner,
                    area: Area::new(corner, [width, high]),
                };
                self.raster.draw_apart(&mut strip, &part);
                let length = width as usize * high as usize * 4;
                rows.add(&strip.as_bytes()[..length])?;
            }
            Ok(())
        })
    }
}
