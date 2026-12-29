//! Pages for the simulator. The runs that are new in a sync go together to an image of their own.

use aratu_scene::{Atlas, Shelves};
use objc2::Message;
use objc2::rc::Retained;
use objc2_core_foundation::{CFRetained, CFType, CGPoint, CGRect, CGSize};
use objc2_core_graphics::CGImage;
use objc2_quartz_core::CALayer;

use super::compose::{Texel, Texels, compose};
use super::pictures::Pictures;
use super::{MARGIN, NewText, RunContent, RunPlace, padded_texels};
use crate::stills::{Order, image_of};

const MAX_ROWS: u32 = 8192;
// Core Animation shows an image as it is if each row is a multiple of 64 bytes, and copies any other.
const TEXELS_TO_SHOW_AS_IT_IS: u32 = 16;

struct Sheet {
    image: Option<CFRetained<CGImage>>,
    size: [usize; 2],
    runs: usize,
}

struct Draft {
    sheet: usize,
    texels: Vec<u8>,
    across: usize,
    shelves: Shelves,
}

impl Draft {
    fn new(sheet: usize, across: u32, ahead: u64) -> Self {
        Self {
            sheet,
            texels: Vec::with_capacity(ahead as usize * 5),
            across: across as usize,
            shelves: Shelves::new(across - 2 * MARGIN, MAX_ROWS - 2 * MARGIN),
        }
    }

    fn allocate(&mut self, [width, height]: [u32; 2]) -> Option<RunPlace> {
        let [x, y, width, height] = self.shelves.allocate(width, height)?;
        let rows = usize::from(y + height) + 2 * MARGIN as usize;
        let used = rows * self.across * size_of::<Texel>();
        self.texels.resize(self.texels.len().max(used), 0);
        let margin = MARGIN as u16;
        Some(RunPlace {
            page: self.sheet,
            region: [x + margin, y + margin, width, height],
        })
    }
}

impl Texels for Draft {
    fn row(&mut self, [x, y]: [usize; 2], width: usize) -> &mut [Texel] {
        let texels: &mut [Texel] = bytemuck::cast_slice_mut(&mut self.texels);
        &mut texels[y * self.across + x..][..width]
    }
}

pub(crate) struct Pages {
    sheets: Vec<Option<Sheet>>,
    draft: Option<Draft>,
    waiting: Vec<(Retained<CALayer>, u32)>,
    pictures: Pictures,
    opacities: Vec<u8>,
}

impl Pages {
    pub(crate) fn new(_: &CALayer) -> Self {
        Self {
            sheets: Vec::new(),
            draft: None,
            waiting: Vec::new(),
            pictures: Pictures::default(),
            opacities: Vec::new(),
        }
    }

    #[expect(clippy::unused_self, reason = "surfaces have something to wait for")]
    pub(crate) fn begin_sync(&mut self) {}

    pub(crate) fn forget_glyphs(&mut self) {
        self.pictures.forget_glyphs();
    }

    pub(crate) fn acquire(
        &mut self,
        atlas: &Atlas,
        run: RunContent,
        _near: Option<usize>,
        new: NewText,
    ) -> Option<u32> {
        if let Some(known) = self.pictures.acquire(run) {
            return Some(known);
        }
        let place = self.allocate(run.size, new)?;
        let draft = self.draft.as_mut()?;
        compose(draft, place.region, atlas, run, &mut self.opacities);
        self.sheets[place.page].as_mut()?.runs += 1;
        Some(self.pictures.insert(run, place))
    }

    pub(crate) fn release(&mut self, picture: u32) {
        self.pictures.release(picture);
    }

    #[expect(clippy::unused_self, reason = "surfaces have several pages")]
    pub(crate) fn page_of(&self, _: u32) -> usize {
        0
    }

    pub(crate) fn show(&mut self, node: &CALayer, picture: u32, _replace: bool) {
        self.waiting.push((node.retain(), picture));
    }

    pub(crate) fn end_sync(&mut self, _: &Atlas) -> Option<usize> {
        self.finish_draft();
        for (node, picture) in self.waiting.drain(..) {
            let place = self.pictures.place(picture);
            if let Some(sheet) = &self.sheets[place.page] {
                sheet.show(&node, place.region);
            }
        }
        self.pictures.remove_released(|place| {
            let sheet = &mut self.sheets[place.page];
            *sheet = sheet.take().and_then(Sheet::without_a_run);
        });
        None
    }

    #[cfg(test)]
    pub(crate) fn open_texels(&self) -> u64 {
        let sheets = self.sheets.iter().flatten();
        sheets
            .map(|sheet| (sheet.size[0] * sheet.size[1]) as u64)
            .sum()
    }

    fn allocate(&mut self, size: [u32; 2], mut new: NewText) -> Option<RunPlace> {
        let place = self.draft.as_mut().and_then(|draft| draft.allocate(size));
        if place.is_some() {
            return place;
        }
        self.finish_draft();
        let is_alone = new.texels <= padded_texels(size);
        new.widest = new.widest.max(size[0]);
        let across = if is_alone {
            size[0] + 2 * MARGIN
        } else {
            new.page_width()
        };
        let across = across.next_multiple_of(TEXELS_TO_SHOW_AS_IT_IS);
        let vacant = self.sheets.iter().position(Option::is_none);
        let sheet = vacant.unwrap_or(self.sheets.len());
        if sheet == self.sheets.len() {
            self.sheets.push(None);
        }
        self.sheets[sheet] = Some(Sheet {
            image: None,
            size: [0, 0],
            runs: 0,
        });
        let draft = Draft::new(sheet, across, new.texels);
        self.draft.insert(draft).allocate(size)
    }

    fn finish_draft(&mut self) {
        let Some(draft) = self.draft.take() else {
            return;
        };
        if let Some(sheet) = &mut self.sheets[draft.sheet] {
            let rows = draft.texels.len() / (draft.across * size_of::<Texel>());
            sheet.size = [draft.across, rows];
            sheet.image = image_of(draft.texels, sheet.size, Order::Bgra);
        }
    }
}

impl Sheet {
    fn without_a_run(mut self) -> Option<Self> {
        self.runs -= 1;
        (self.runs > 0).then_some(self)
    }

    fn show(&self, node: &CALayer, region: [u16; 4]) {
        let image: Option<&CFType> = self.image.as_deref().map(AsRef::as_ref);
        // SAFETY: a `CGImage` is one of the object types a layer accepts as its contents.
        unsafe { node.setContents(image.map(AsRef::as_ref)) };
        let [x, y, width, height] = region.map(f64::from);
        let [across, down] = self.size.map(|side| side as f64);
        node.setContentsRect(CGRect {
            origin: CGPoint {
                x: x / across,
                y: y / down,
            },
            size: CGSize {
                width: width / across,
                height: height / down,
            },
        });
    }
}

#[cfg(test)]
mod tests {
    use aratu_scene::Rgba;

    use super::super::RunGlyph;
    use super::*;

    fn letters<const N: usize>(atlas: &mut Atlas, sizes: [u32; N]) -> [RunGlyph; N] {
        sizes.map(|size| {
            let region = atlas.allocate(size, size).expect("room in the atlas");
            atlas.write(region, &vec![255; (size * size) as usize]);
            RunGlyph { region, at: [0, 0] }
        })
    }

    fn show(pages: &mut Pages, atlas: &Atlas, letters: &[RunGlyph]) -> Vec<u32> {
        let node = CALayer::new();
        let size_of = |letter: &RunGlyph| {
            let [.., width, height] = letter.region.map(u32::from);
            [width, height]
        };
        let mut new = NewText::default();
        for letter in letters {
            new.add_run(size_of(letter));
        }
        let shown = letters.iter().map(|letter| {
            let run = RunContent {
                color: Rgba::rgb(9, 1, 143),
                glyphs: std::slice::from_ref(letter),
                size: size_of(letter),
            };
            let picture = pages.acquire(atlas, run, None, new).expect("room");
            pages.show(&node, picture, true);
            new.remove_run(size_of(letter));
            picture
        });
        let shown = shown.collect();
        pages.end_sync(atlas);
        shown
    }

    #[test]
    fn the_runs_of_a_sync_share_an_image_and_one_alone_has_a_tight_one() {
        let mut atlas = Atlas::new(512, 512);
        let mut pages = Pages::new(&CALayer::new());
        let some = letters(&mut atlas, [20, 30, 25]);
        let first = show(&mut pages, &atlas, &some);
        let screen = pages.open_texels();
        assert_eq!(screen, 34 * 16 * (1 + 30 + 1 + 20 + 1));

        let alone = letters(&mut atlas, [40]);
        let last = show(&mut pages, &atlas, &alone);
        assert_eq!(pages.open_texels(), screen + 48 * 42);
        assert_eq!(show(&mut pages, &atlas, &some), first, "known already");
        assert_eq!(pages.open_texels(), screen + 48 * 42);

        pages.release(last[0]);
        pages.end_sync(&atlas);
        assert_eq!(pages.open_texels(), screen, "an image goes with its runs");
    }

    #[test]
    fn a_run_wider_than_a_page_has_an_image_that_holds_it() {
        let mut atlas = Atlas::new(2_048, 4_096);
        let mut pages = Pages::new(&CALayer::new());
        let wide = letters(&mut atlas, [30, 1_500, 30]);
        show(&mut pages, &atlas, &wide);
        let images: Vec<_> = pages.sheets.iter().flatten().collect();
        assert_eq!(images.len(), 1);
        assert_eq!(images[0].size[0], 1_504);
        assert!(images[0].image.is_some());
    }
}
