//! Several threads that draw together what takes one of them long.

use std::sync::{LazyLock, Mutex, PoisonError};
use std::thread;

use crate::canvas::{Area, Canvas, Surface};
use crate::part::Part;
use crate::raster::Raster;
use crate::shadows::ShadowMasks;

const BAND_ROWS: usize = 128;
const MOST_THREADS: usize = 4;
const STACK_BYTES: usize = 256 << 10;
// 0.2 ms of a fast processor and 2 of a slow one. To start a thread takes 0.02 to 0.1.
const PIXELS_WORTH_A_THREAD: usize = 300_000;

struct Band<'a> {
    canvas: Canvas<'a>,
    part: Part<'a>,
}

fn bands_of<'a>(surface: &'a mut impl Surface, part: &Part<'a>) -> impl Iterator<Item = Band<'a>> {
    let stride = surface.stride();
    let (layers, clear, over) = (part.layers, part.clear, part.over);
    let [left, top] = part.corner;
    let Area { across, down } = part.area.clone();
    let first_row = (down.start - top) as usize;
    let rows = surface.pixels()[first_row * stride..].chunks_mut(BAND_ROWS * stride);
    let starts = down.clone().step_by(BAND_ROWS);
    starts.zip(rows).map(move |(start, rows)| Band {
        canvas: Canvas::from_rows(rows, stride),
        part: Part {
            layers,
            clear,
            over,
            corner: [left, start],
            area: Area {
                across: across.clone(),
                down: start..down.end.min(start + BAND_ROWS as i32),
            },
        },
    })
}

fn threads_worth(pixels: usize) -> usize {
    static PROCESSORS: LazyLock<usize> =
        LazyLock::new(|| thread::available_parallelism().map_or(1, usize::from));
    let worth = pixels.div_ceil(PIXELS_WORTH_A_THREAD).max(1);
    if worth == 1 {
        return 1;
    }
    worth.min(MOST_THREADS).min(*PROCESSORS)
}

impl Raster {
    /// Draws parts of the scene, each into a surface of its own.
    pub fn draw_parts<'a, S: Surface + 'a>(
        &mut self,
        parts: impl IntoIterator<Item = (&'a mut S, &'a Part<'a>)>,
    ) {
        let parts: Vec<_> = parts.into_iter().collect();
        let pixels = parts
            .iter()
            .map(|(_, part)| part.area.across.len() * part.area.down.len());
        let threads = threads_worth(pixels.sum());
        let mut masks = std::mem::take(&mut self.masks);
        masks.resize_with(threads.max(masks.len()), ShadowMasks::default);
        let (own, others) = masks.split_at_mut(1);
        if threads == 1 {
            for (surface, part) in parts {
                self.draw_part(Canvas::new(surface), part, &mut own[0]);
            }
        } else {
            let bands = parts
                .into_iter()
                .flat_map(|(surface, part)| bands_of(surface, part));
            self.draw_together(bands.collect(), &mut own[0], &mut others[..threads - 1]);
        }
        self.masks = masks;
    }

    /// Draws a part of the scene with this thread alone.
    pub fn draw_apart(&mut self, surface: &mut impl Surface, part: &Part<'_>) {
        let mut masks = self.masks.pop().unwrap_or_default();
        self.draw_part(Canvas::new(surface), part, &mut masks);
        self.masks.push(masks);
    }

    fn draw_together(
        &self,
        bands: Vec<Band<'_>>,
        own: &mut ShadowMasks,
        others: &mut [ShadowMasks],
    ) {
        let left = Mutex::new(bands);
        let next = || left.lock().unwrap_or_else(PoisonError::into_inner).pop();
        let draw = |masks: &mut ShadowMasks| {
            while let Some(Band { canvas, part }) = next() {
                self.draw_part(canvas, &part, masks);
            }
        };
        thread::scope(|scope| {
            for masks in others {
                let thread = thread::Builder::new().name("aratu-tiles".into());
                let started = thread
                    .stack_size(STACK_BYTES)
                    .spawn_scoped(scope, || draw(masks));
                if started.is_err() {
                    break;
                }
            }
            draw(own);
        });
    }
}
