//! One page: a picture of all of it, and once somebody zooms a sharp one of what is seen, over it.

use aratu_ui::images::blank;
use aratu_ui::{
    Element, Fit, Image, Rgba, Signal, column, display_scale, effect, is_screen_reader_on,
    made_image, memo, scope, show, signal, spawn, untrack,
};

use crate::Document;
use crate::view::Viewer;
use crate::words;
use crate::worker::Part;

const MOST_PIXELS_OF_A_SIDE: f32 = 4_096.0;
const SHARP_ENOUGH: f32 = 1.1;
const AROUND: f32 = 48.0;

#[derive(Clone, PartialEq)]
struct Detail {
    zoom: f32,
    area: [f32; 4],
    image: Image,
}

impl Detail {
    fn covers(&self, zoom: f32, seen: [f32; 4]) -> bool {
        let [left, top, width, height] = self.area;
        let is_around = seen[0] >= left - 0.5
            && seen[1] >= top - 0.5
            && seen[0] + seen[2] <= left + width + 0.5
            && seen[1] + seen[3] <= top + height + 0.5;
        is_around && (self.zoom / zoom - 1.0).abs() < 0.01
    }
}

pub(crate) fn paper(document: &Document, viewer: Viewer, page: usize) -> Element {
    let frame = memo(move || {
        viewer
            .sheets
            .with(|sheets| sheets.frame(page, viewer.zoom.get()))
    });
    let side = move |side: usize| move || frame.get()[side];
    let detail = signal(None);
    follow_zoom(document, viewer, page, detail);
    let sharp = show(
        move || detail.with(Option::is_some),
        move || sharp_part(viewer, detail),
    );
    let count = document.pages();
    let text = text_for_a_reader(document, page);
    column()
        .absolute()
        .left(side(0))
        .top(side(1))
        .width(side(2))
        .height(side(3))
        .background(Rgba::WHITE)
        .clip()
        .child(whole_page(document, viewer, page).absolute().inset(0.0))
        .child(sharp)
        .accessibility_label(move || words::page_of(page + 1, count))
        .accessibility_value(move || text.get())
}

fn white() -> Image {
    blank([1; 2], Rgba::WHITE)
}

fn whole_page(document: &Document, viewer: Viewer, page: usize) -> Element {
    let shown = signal(white());
    let document = document.clone();
    let width = memo(move || {
        let width = viewer.sheets.with(|sheets| sheets.width);
        (width * display_scale()).round().min(MOST_PIXELS_OF_A_SIDE) as u32
    });
    effect(move || {
        if width.get() == 0 {
            return;
        }
        if let Some(drawn) = document.draw(document.whole(page, width.get())) {
            spawn(async move {
                if let Some(image) = drawn.await {
                    shown.set(image);
                }
            });
        }
    });
    made_image(move || shown.get().into()).fit(Fit::Fill)
}

fn sharp_part(viewer: Viewer, detail: Signal<Option<Detail>>) -> Element {
    let side = move |side: usize| {
        move || {
            let area = detail.with(|detail| detail.as_ref().map(|detail| detail.area[side]));
            area.unwrap_or_default() * viewer.zoom.get()
        }
    };
    let image = move || {
        let image = detail.with(|detail| detail.as_ref().map(|detail| detail.image.clone()));
        image.unwrap_or_else(white).into()
    };
    made_image(image)
        .fit(Fit::Fill)
        .absolute()
        .left(side(0))
        .top(side(1))
        .width(side(2))
        .height(side(3))
}

fn follow_zoom(document: &Document, viewer: Viewer, page: usize, detail: Signal<Option<Detail>>) {
    let (document, is_drawing) = (document.clone(), signal(false));
    let (drawings, ()) = scope(|| ());
    effect(move || {
        viewer.looks.get();
        if is_drawing.get() {
            return;
        }
        let (view, sheets) = untrack(|| (viewer.view(), viewer.sheets.get()));
        let seen = |around| {
            let seen = sheets.seen_of(page, view, around);
            seen.filter(|_| view.zoom > SHARP_ENOUGH)
        };
        let Some((seen, area)) = seen(0.0).zip(seen(AROUND)) else {
            return detail.set(None);
        };
        let is_there =
            |detail: &Option<Detail>| detail.as_ref().is_some_and(|it| it.covers(view.zoom, seen));
        if detail.with_untracked(is_there) {
            return;
        }
        let on_paper = document.size_of(page)[0] / sheets.width;
        let scale = view.zoom * untrack(display_scale);
        let pixels = |side: f32| (side * scale).round().clamp(1.0, MOST_PIXELS_OF_A_SIDE) as u32;
        let part = Part {
            page,
            area: area.map(|side| side * on_paper),
            pixels: [pixels(area[2]), pixels(area[3])],
        };
        let Some(drawn) = document.draw(part) else {
            return;
        };
        is_drawing.set(true);
        let show = async move {
            if let Some(image) = drawn.await {
                let zoom = view.zoom;
                detail.set(Some(Detail { zoom, area, image }));
            }
            is_drawing.set(false);
        };
        drawings.run(|| spawn(show));
    });
}

fn text_for_a_reader(document: &Document, page: usize) -> Signal<String> {
    let (document, text) = (document.clone(), signal(String::new()));
    effect(move || {
        if is_screen_reader_on() {
            let document = document.clone();
            spawn(async move { text.set(document.text_of(page).await) });
        }
    });
    text
}
