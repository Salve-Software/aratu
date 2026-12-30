use aratu_ui::images::blank;
use aratu_ui::{
    Element, Fit, Image, ImageSource, IntoText, Rgba, display_scale, made_image, memo, signal,
};

use crate::{CodeKind, QrGrid, bars};

const MARGIN_OF_QR: usize = 4;
const MARGIN_OF_BARS: usize = 10;
const DARK: [u8; 4] = [0, 0, 0, u8::MAX];
const LIGHT: [u8; 4] = [u8::MAX; 4];

/// A square with the QR code of a text or an address, black on white also in the dark, as it has to be read. It has
/// the width that it is given, with the margin that belongs around it, and is white if the text is too long for a code.
pub fn qr_code<Kind>(text: impl IntoText<Kind>) -> Element {
    let text = text.into_text_reader();
    let grid = memo(move || QrGrid::new(&text()));
    let paint = move |pixels: [usize; 2]| {
        grid.with(|grid| {
            let grid = grid.as_ref()?;
            let count = grid.size() + 2 * MARGIN_OF_QR;
            let module = whole(pixels[0].min(pixels[1]) as f32 / count as f32);
            let [columns, rows] = pixels.map(|side| modules_along(side, module, grid.size()));
            paint(&columns, &rows, |module| grid.is_dark(module))
        })
    };
    painted(paint).aspect_ratio(1.0)
}

/// A text as bars, black on white also in the dark. They fill the height that they are given. It is white if the text is
/// none that its kind can say, as an `Ean13` with a wrong last digit.
pub fn bar_code<Kind>(kind: CodeKind, text: impl IntoText<Kind>) -> Element {
    let text = text.into_text_reader();
    if kind == CodeKind::Qr {
        return qr_code(text);
    }
    let bars = memo(move || bars(kind, &text()));
    let paint = move |pixels: [usize; 2]| {
        bars.with(|bars| {
            let bars = bars.as_ref()?;
            let count = bars.len() + 2 * MARGIN_OF_BARS;
            let columns = modules_along(
                pixels[0],
                whole(pixels[0] as f32 / count as f32),
                bars.len(),
            );
            paint(&columns, &vec![Some(0); pixels[1]], |[x, _]| bars[x])
        })
    };
    painted(paint)
}

fn painted(paint: impl Fn([usize; 2]) -> Option<Image> + 'static) -> Element {
    let size = signal([0.0; 2]);
    let source = move || {
        let scale = display_scale();
        let pixels = size.get().map(|side| (side * scale).round() as usize);
        ImageSource::Pixels(paint(pixels).unwrap_or_else(|| blank([1; 2], Rgba::WHITE)))
    };
    let shown = made_image(source).fit(Fit::Fill).measure(size);
    shown.background(Rgba::WHITE)
}

// So that no module is wider than others, unless there is less than a pixel for each.
fn whole(module: f32) -> f32 {
    if module >= 1.0 {
        module.floor()
    } else {
        module
    }
}

fn modules_along(pixels: usize, module: f32, count: usize) -> Vec<Option<usize>> {
    let start = ((pixels as f32 - module * count as f32) / 2.0).floor();
    let at = |pixel: usize| (pixel as f32 + 0.5 - start) / module;
    let index = |at: f32| (at >= 0.0 && at < count as f32).then_some(at as usize);
    (0..pixels).map(|pixel| index(at(pixel))).collect()
}

fn paint(
    columns: &[Option<usize>],
    rows: &[Option<usize>],
    is_dark: impl Fn([usize; 2]) -> bool,
) -> Option<Image> {
    let width = columns.len() * LIGHT.len();
    let mut texels: Vec<u8> = Vec::with_capacity(width * rows.len());
    for (y, row) in rows.iter().enumerate() {
        if y > 0 && rows[y - 1] == *row {
            texels.extend_from_within(texels.len() - width..);
            continue;
        }
        texels.extend(columns.iter().flat_map(|column| {
            let module = column.zip(*row).map(|(x, y)| [x, y]);
            if module.is_some_and(&is_dark) {
                DARK
            } else {
                LIGHT
            }
        }));
    }
    Image::new(columns.len() as u32, rows.len() as u32, texels)
}

#[cfg(test)]
mod tests {
    use aratu_ui::{Headless, column};

    use super::*;
    use crate::{Code, read_codes};

    const LINK: &str = "https://tide.example/7";

    fn shown(width: f32, scale: f32, code: impl Fn() -> Element + 'static) -> Image {
        let mut app = Headless::new(width, 400.0, scale, move || {
            column().child(code().accessibility_label("A code"))
        });
        app.settle();
        let scene = app.scene();
        let mut styles = scene
            .layers()
            .iter()
            .flat_map(|layer| layer.pictures.styles());
        let slot = styles.next().expect("one picture").image();
        scene.images.slot(slot).expect("its image").1.clone()
    }

    #[test]
    fn what_is_shown_can_be_read_and_has_no_gray() {
        for (width, scale) in [(120.0, 1.0), (97.0, 2.0), (200.0, 3.0), (30.0, 1.0)] {
            let image = shown(width, scale, || qr_code(LINK));
            assert_eq!(image.width(), (width * scale) as u32);
            assert!(
                image
                    .pixels()
                    .as_chunks()
                    .0
                    .iter()
                    .all(|it| *it == DARK || *it == LIGHT)
            );
            let codes = read_codes(&image, &[CodeKind::Qr]);
            let is_large = width > 40.0;
            assert_eq!(
                codes,
                vec![Code::new(CodeKind::Qr, LINK); usize::from(is_large)]
            );
        }
        let product = || bar_code(CodeKind::Ean13, "7891000100103").height(80.0);
        let codes = read_codes(&shown(250.0, 2.0, product), &[CodeKind::Ean13]);
        assert_eq!(codes, [Code::new(CodeKind::Ean13, "7891000100103")]);
    }

    #[test]
    fn what_a_kind_cannot_say_is_white() {
        let image = shown(120.0, 1.0, || {
            bar_code(CodeKind::Ean8, "96385075").height(80.0)
        });
        assert!(image.pixels().iter().all(|channel| *channel == u8::MAX));
    }
}
