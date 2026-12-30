use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use aratu_ui::images::blank;
use aratu_ui::{Headless, Image, Rgba, Signal, column, reply, signal, spawn};

use crate::worker::{Engine, Part, Worker};
use crate::{Document, Error, PdfSource, open_documents_with, pdf};

const A4: [f32; 2] = [600.0, 850.0];
const VIEW: [f32; 2] = [300.0, 500.0];
const SCALE: f32 = 2.0;
const HEIGHT_OF_PAGE: f32 = 425.0;
const GAP: f32 = 10.0;

// By the name of the test that asked for it.
static DRAWN: Mutex<Vec<(PathBuf, Part)>> = Mutex::new(Vec::new());

fn drawn() -> MutexGuard<'static, Vec<(PathBuf, Part)>> {
    DRAWN.lock().unwrap_or_else(PoisonError::into_inner)
}

fn take_drawn(test: &str) -> Vec<Part> {
    let mut drawn = drawn();
    let of_test = drawn.extract_if(.., |(by, _)| by.as_os_str() == test);
    of_test.map(|(_, part)| part).collect()
}

struct Painter(PathBuf);

impl Engine for Painter {
    fn open(source: &PdfSource, _password: Option<&str>) -> Result<Self, Error> {
        match source {
            PdfSource::File(test) => Ok(Self(test.clone())),
            _ => Err(Error::Damaged),
        }
    }

    fn sizes(&self) -> Vec<[f32; 2]> {
        Vec::new()
    }

    fn draw(&self, part: Part) -> Option<Image> {
        drawn().push((self.0.clone(), part));
        Some(blank(part.pixels, Rgba::BLACK))
    }

    fn text(&self, page: usize) -> Option<String> {
        Some(format!("words of {page}"))
    }
}

fn painted(test: &str, pages: usize) -> Document {
    let (sender, _opened) = reply();
    let worker = Worker::start::<Painter>(test.into(), None, sender);
    Document::new(vec![A4; pages], Some(worker))
}

fn open(document: Document) -> (Headless, Signal<usize>) {
    let page = signal(0);
    let mut app = Headless::new(VIEW[0], VIEW[1], SCALE, move || {
        column().fill().child(pdf(&document).page(page))
    });
    app.settle();
    (app, page)
}

fn top_of(app: &Headless, page: usize) -> f32 {
    let label = format!("Page {page} of 5");
    let found = app.find(&label);
    let found = found.unwrap_or_else(|| panic!("no {label:?}: {:?}", app.read()));
    found.frame[1]
}

// Also where the edge of the view cuts it.
fn paper_at(app: &Headless, [x, y]: [f32; 2]) -> [f32; 4] {
    let scene = app.scene();
    let layers = scene.order().iter().map(|layer| &scene[*layer]);
    let papers = layers.flat_map(|layer| {
        let [across, down] = layer.placement().offset;
        let quads = layer.quads.rects().iter().zip(layer.quads.styles());
        quads.filter_map(move |(rect, style)| {
            let is_paper = style.fill == Rgba::WHITE && rect.w > 0.0;
            is_paper.then_some([rect.x + across, rect.y + down, rect.w, rect.h])
        })
    });
    let papers: Vec<_> = papers.collect();
    let is_there = |paper: &&[f32; 4]| {
        paper[0] <= x && x < paper[0] + paper[2] && paper[1] <= y && y < paper[1] + paper[3]
    };
    let found = papers.iter().find(is_there).copied();
    found.unwrap_or_else(|| panic!("no paper: {papers:?}"))
}

fn tap_twice(app: &mut Headless, [x, y]: [f32; 2]) {
    app.advance(1.0);
    for _ in 0..2 {
        app.tap_at(x, y);
    }
    rest(app);
}

fn rest(app: &mut Headless) {
    app.settle();
    app.advance(0.3);
    app.settle();
}

fn is_near(one: [f32; 4], other: [f32; 4]) -> bool {
    one.iter()
        .zip(other)
        .all(|(one, other)| (one - other).abs() < 1.0)
}

#[test]
fn a_finger_goes_through_the_pages_and_a_signal_knows_which() {
    let (mut app, page) = open(Document::blank([A4; 5]));
    assert_eq!(
        [top_of(&app, 1), top_of(&app, 2)],
        [0.0, HEIGHT_OF_PAGE + GAP]
    );
    app.press([150.0, 450.0]);
    app.move_finger([150.0, 50.0], 0.5);
    app.settle();
    assert_eq!(page.get(), 1);
    app.lift();
    page.set(3);
    app.settle();
    assert_eq!(top_of(&app, 4), 0.0);
    page.set(4);
    app.settle();
    assert_eq!(page.get(), 4, "though the end comes before its top is up");
}

#[test]
fn two_fingers_zoom_what_is_between_them() {
    let (mut app, _) = open(Document::blank([A4; 5]));
    app.drag([150.0, 400.0], [150.0, 100.0], 0.5);
    app.settle();
    let about = [100.0, 200.0];
    let before = paper_at(&app, about);
    app.pinch(about, [40.0, 120.0], 0.0, 0.3);
    app.settle();
    let after = paper_at(&app, about);
    let zoom = after[2] / before[2];
    assert!((2.0..3.2).contains(&zoom), "{zoom}");
    let expected = [
        about[0] + (before[0] - about[0]) * zoom,
        about[1] + (before[1] - about[1]) * zoom,
        before[2] * zoom,
        before[3] * zoom,
    ];
    assert!(is_near(after, expected), "{after:?}, not {expected:?}");
    app.drag([200.0, 300.0], [150.0, 240.0], 0.5);
    app.settle();
    let moved = paper_at(&app, about);
    assert!(moved[0] < after[0] - 20.0 && moved[1] < after[1] - 20.0);
}

#[test]
fn pages_do_not_stay_smaller_than_the_view_nor_nearer_than_can_be_read() {
    let (mut app, _) = open(Document::blank([A4; 5]));
    let middle = [150.0, 200.0];
    let at_first = paper_at(&app, middle);
    app.pinch(middle, [200.0, 60.0], 0.0, 0.3);
    let small = paper_at(&app, middle);
    assert!(small[2] < 290.0 && small[0] > 5.0, "{small:?}");
    app.settle();
    let rests = paper_at(&app, middle);
    assert!(is_near(rests, at_first), "{rests:?}");
    for _ in 0..3 {
        app.pinch(middle, [30.0, 290.0], 0.0, 0.3);
        app.settle();
    }
    let largest = paper_at(&app, middle);
    assert!((largest[2] - 6.0 * VIEW[0]).abs() < 1.0, "{largest:?}");
}

#[test]
fn two_taps_go_nearer_and_back() {
    let (mut app, _) = open(Document::blank([A4; 5]));
    let there = [100.0, 200.0];
    tap_twice(&mut app, there);
    let near = paper_at(&app, there);
    assert!(is_near(near, [-150.0, -300.0, 750.0, 1_062.5]), "{near:?}");
    tap_twice(&mut app, there);
    let rests = paper_at(&app, there);
    assert!(
        is_near(rests, [0.0, 0.0, VIEW[0], HEIGHT_OF_PAGE]),
        "{rests:?}"
    );
}

#[test]
fn a_page_that_is_asked_for_and_a_finger_end_a_zoom_that_goes_on() {
    let (mut app, page) = open(Document::blank([A4; 5]));
    for _ in 0..2 {
        app.tap_at(100.0, 200.0);
    }
    app.advance(0.1);
    page.set(2);
    app.settle();
    assert_eq!((page.get(), top_of(&app, 3)), (2, 0.0));

    for _ in 0..2 {
        app.tap_at(100.0, 200.0);
    }
    app.advance(0.1);
    app.press([150.0, 300.0]);
    let before = paper_at(&app, [150.0, 300.0]);
    app.advance(0.5);
    app.move_finger([150.0, 260.0], 0.2);
    let after = paper_at(&app, [150.0, 260.0]);
    assert_eq!(before[2], after[2], "nearer no more");
    assert!(
        (20.0..=40.0).contains(&(before[1] - after[1])),
        "{before:?} {after:?}"
    );
}

#[test]
fn what_is_near_is_drawn_again_in_all_its_pixels() {
    let (mut app, page) = open(painted("near", 40));
    let whole = take_drawn("near");
    assert!(whole.len() < 6 && whole[0].page == 0, "{whole:?}");
    assert!(whole.iter().all(|part| part.pixels == [600, 850]));

    tap_twice(&mut app, [100.0, 200.0]);
    let sharp = take_drawn("near");
    assert!((1..=2).contains(&sharp.len()), "{sharp:?}");
    let around = [150.0 - 48.0, 300.0 - 48.0, 300.0 + 96.0, 500.0 + 96.0];
    let last = sharp.last().expect("a part");
    let on_paper = around.map(|side| side / 2.5 * A4[0] / VIEW[0]);
    assert!(is_near(last.area, on_paper), "{last:?}, not {on_paper:?}");
    assert_eq!(last.pixels, [792, 1_192]);

    app.advance(1.0);
    assert_eq!(take_drawn("near"), [], "it is there");
    page.set(30);
    rest(&mut app);
    let drawn = take_drawn("near");
    assert!(
        drawn
            .iter()
            .any(|part| part.page == 30 && part.pixels[1] > 850)
    );
}

#[test]
fn an_app_has_a_picture_and_the_words_of_a_page() {
    let answers = signal(None);
    let mut app = Headless::new(VIEW[0], VIEW[1], 1.0, move || {
        let document = painted("picture", 3);
        spawn(async move {
            let picture = document.picture(1, 60).await.expect("a picture");
            let size = [picture.width(), picture.height()];
            answers.set(Some((size, document.text_of(2).await)));
        });
        column()
    });
    app.settle();
    assert_eq!(answers.get(), Some(([60, 85], "words of 2".into())));
}

#[test]
fn a_test_says_what_opens() {
    let opened = signal(Vec::new());
    let mut app = Headless::new(VIEW[0], VIEW[1], 1.0, move || {
        let bill = b"%PDF-1.4";
        spawn(async move {
            let mut all = vec![
                Document::open(bill).await,
                Document::open("/nowhere/bill.pdf").await,
            ];
            open_documents_with(|_, password| match password {
                Some("7") => Ok(Document::blank([A4; 9])),
                _ => Err(Error::Locked),
            });
            all.push(Document::open(bill).await);
            all.push(Document::unlock(bill, "7").await);
            let pages = all.into_iter();
            opened.set(
                pages
                    .map(|it| it.map(|document| document.pages()))
                    .collect(),
            );
        });
        column()
    });
    app.settle();
    let expected = [Ok(3), Err(Error::NotFound), Err(Error::Locked), Ok(9)];
    assert_eq!(opened.get(), expected);
}
