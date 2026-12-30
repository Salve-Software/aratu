//! `PDFKit`. Core Graphics draws pages too, and leaves out what somebody wrote into a form.

use aratu_system::load_system_framework;
use aratu_ui::Image;
use objc2::msg_send;
use objc2::rc::{Allocated, Retained, autoreleasepool};
use objc2::runtime::{AnyClass, AnyObject};
use objc2_core_foundation::{CFRetained, CGRect};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGColorSpace, CGContext, CGImageAlphaInfo, CGImageByteOrderInfo,
    kCGColorSpaceSRGB,
};
use objc2_foundation::{NSData, NSString, NSURL};

use crate::worker::Part;
use crate::{Error, PdfSource, worker};

// `kPDFDisplayBoxCropBox`: what of a page is meant to be seen.
const CROP_BOX: isize = 1;

pub(crate) struct Engine {
    document: Retained<AnyObject>,
}

impl worker::Engine for Engine {
    fn open(source: &PdfSource, password: Option<&str>) -> Result<Self, Error> {
        if let PdfSource::File(path) = source
            && !path.exists()
        {
            return Err(Error::NotFound);
        }
        load_system_framework("PDFKit");
        let class = AnyClass::get(c"PDFDocument").ok_or(Error::Unsupported)?;
        // SAFETY: these are initializers of the class, which return nil for what is no document, and its methods.
        unsafe {
            let document: Allocated<AnyObject> = msg_send![class, alloc];
            let document: Option<Retained<AnyObject>> = match source {
                PdfSource::File(path) => {
                    let path = NSString::from_str(&path.to_string_lossy());
                    msg_send![document, initWithURL: &*NSURL::fileURLWithPath(&path)]
                }
                PdfSource::Static(bytes) => {
                    msg_send![document, initWithData: &*NSData::with_bytes(bytes)]
                }
                PdfSource::Bytes(bytes) => {
                    msg_send![document, initWithData: &*NSData::with_bytes(bytes)]
                }
            };
            let document = document.ok_or(Error::Damaged)?;
            let is_locked: bool = msg_send![&*document, isLocked];
            let is_open = !is_locked
                || password.is_some_and(|password| {
                    let password = NSString::from_str(password);
                    msg_send![&*document, unlockWithPassword: &*password]
                });
            is_open.then_some(Self { document }).ok_or(Error::Locked)
        }
    }

    fn sizes(&self) -> Vec<[f32; 2]> {
        // SAFETY: the document has this property.
        let count: usize = unsafe { msg_send![&*self.document, pageCount] };
        let size = |page| autoreleasepool(|_| self.page(page).map(|page| size_of(&page)));
        (0..count).filter_map(size).collect()
    }

    fn draw(&self, part: Part) -> Option<Image> {
        autoreleasepool(|_| {
            let page = self.page(part.page)?;
            let [_, high] = size_of(&page).map(f64::from);
            let mut texels = vec![u8::MAX; part.pixels.iter().product::<u32>() as usize * 4];
            let context = context_over(&mut texels, part.pixels)?;
            let [left, top, width, height] = part.area.map(f64::from);
            let [across, down] = part.pixels.map(f64::from);
            CGContext::scale_ctm(Some(&context), across / width, down / height);
            CGContext::translate_ctm(Some(&context), -left, top + height - high);
            // SAFETY: the page has this method, which draws into the context and does not keep it.
            let _: () = unsafe { msg_send![&*page, drawWithBox: CROP_BOX, toContext: &*context] };
            drop(context);
            Image::new(part.pixels[0], part.pixels[1], texels)
        })
    }

    fn text(&self, page: usize) -> Option<String> {
        autoreleasepool(|_| {
            let page = self.page(page)?;
            // SAFETY: the page has this property, which is nil if there are no words on it.
            let text: Option<Retained<NSString>> = unsafe { msg_send![&*page, string] };
            text.map(|text| text.to_string())
        })
    }
}

impl Engine {
    fn page(&self, page: usize) -> Option<Retained<AnyObject>> {
        // SAFETY: the document has these, and pages from 0 to that count.
        unsafe {
            let count: usize = msg_send![&*self.document, pageCount];
            if page >= count {
                return None;
            }
            msg_send![&*self.document, pageAtIndex: page]
        }
    }
}

fn size_of(page: &AnyObject) -> [f32; 2] {
    // SAFETY: the page has both, and tells the turn in degrees, by quarters.
    let (frame, turn): (CGRect, isize) = unsafe {
        (
            msg_send![page, boundsForBox: CROP_BOX],
            msg_send![page, rotation],
        )
    };
    let size = [frame.size.width as f32, frame.size.height as f32].map(|side| side.max(1.0));
    if turn % 180 == 0 {
        size
    } else {
        [size[1], size[0]]
    }
}

fn context_over(texels: &mut [u8], [columns, rows]: [u32; 2]) -> Option<CFRetained<CGContext>> {
    // SAFETY: the name is a Core Graphics constant.
    let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }))?;
    let layout = CGImageAlphaInfo::PremultipliedLast.0 | CGImageByteOrderInfo::Order32Big.0;
    let (columns, rows) = (columns as usize, rows as usize);
    // SAFETY: there is room for all rows, and the caller has the texels for longer than the context.
    unsafe {
        CGBitmapContextCreate(
            texels.as_mut_ptr().cast(),
            columns,
            rows,
            8,
            columns * 4,
            Some(&space),
            layout,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worker::Engine as _;
    use crate::written::{Written, written};

    const RED: [u8; 3] = [255, 0, 0];
    const WHITE: [u8; 3] = [255; 3];

    fn open(pages: &[Written]) -> Engine {
        Engine::open(&written(pages).into(), None).expect("a document")
    }

    fn color_at(image: &Image, [x, y]: [u32; 2]) -> [u8; 3] {
        let at = ((y * image.width() + x) * 4) as usize;
        let color = &image.pixels()[at..at + 3];
        color.try_into().expect("three")
    }

    // Each page has a red square in the corner at its top left, as it is seen.
    #[test]
    fn pages_are_drawn_as_they_are_seen() {
        let pages = [
            Written::new([200.0, 100.0]).with("1 0 0 rg 0 80 20 20 re f"),
            Written::new([100.0, 200.0])
                .turned(90)
                .with("1 0 0 rg 0 0 20 20 re f"),
            Written::new([200.0, 100.0])
                .turned(180)
                .with("1 0 0 rg 180 0 20 20 re f"),
            Written::new([100.0, 200.0])
                .turned(270)
                .with("1 0 0 rg 80 180 20 20 re f"),
            Written::new([300.0, 300.0])
                .cropped([50.0, 100.0, 250.0, 200.0])
                .with("1 0 0 rg 50 180 20 20 re f"),
        ];
        let engine = open(&pages);
        assert_eq!(engine.sizes(), [[200.0, 100.0]; 5]);
        for page in 0..pages.len() {
            let whole = Part {
                page,
                area: [0.0, 0.0, 200.0, 100.0],
                pixels: [400, 200],
            };
            let image = engine.draw(whole).expect("a page");
            let seen = [[10, 10], [36, 36], [50, 10], [10, 50], [390, 190]];
            let seen = seen.map(|at| color_at(&image, at));
            assert_eq!(seen, [RED, RED, WHITE, WHITE, WHITE], "page {page}");
            let part = Part {
                area: [10.0, 10.0, 20.0, 10.0],
                pixels: [80, 40],
                ..whole
            };
            let image = engine.draw(part).expect("a part");
            let seen = [[2, 2], [36, 36], [44, 20], [78, 38]].map(|at| color_at(&image, at));
            assert_eq!(seen, [RED, RED, WHITE, WHITE], "a part of page {page}");
        }
    }

    #[test]
    fn what_is_no_document_is_told() {
        let no_file = PdfSource::from("/nowhere/bill.pdf");
        assert_eq!(Engine::open(&no_file, None).err(), Some(Error::NotFound));
        let letter = PdfSource::from(b"Dear Ana,".as_slice());
        assert_eq!(Engine::open(&letter, None).err(), Some(Error::Damaged));
    }

    #[test]
    fn the_words_of_a_page_are_known() {
        let words = "BT /F1 12 Tf 20 50 Td (Pier 3) Tj ET";
        let engine = open(&[
            Written::new([200.0, 100.0]).with(words),
            Written::new([200.0, 100.0]),
        ]);
        assert_eq!(engine.text(0).as_deref().map(str::trim), Some("Pier 3"));
        assert_eq!(engine.text(1).unwrap_or_default().trim(), "");
        assert_eq!(engine.text(2), None);
    }
}
