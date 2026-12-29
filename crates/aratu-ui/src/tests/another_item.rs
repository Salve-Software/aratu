//! A row that is given another item, which must not show how it goes from one to the other.

use aratu_scene::Scene;

use crate::host::flush;
use crate::{
    Element, Rgba, Section, SectionRow, Signal, Spring, Transition, animation, effect, list, mount,
    row, section_list, show, signal, spring, sprung,
};

const MARK: Rgba = Rgba::rgb(255, 0, 0);
const ROW: f32 = 30.0;

fn flush(scene: &mut Scene) {
    flush::flush(scene, 100.0, 100.0, 1.0);
}

fn open(position: Signal<f64>, item: impl Fn(Signal<usize>) -> Element + 'static) -> Scene {
    let mut scene = Scene::new();
    let rows = list(1_000, ROW, item).position(position).fill();
    mount(&mut scene, rows, 100.0, 100.0, 1.0);
    flush(&mut scene);
    scene
}

fn show_row(scene: &mut Scene, position: Signal<f64>, index: usize) {
    position.set(index as f64 * f64::from(ROW));
    flush(scene);
}

// The left side and the opacity of each mark, from the top.
fn marks(scene: &Scene) -> Vec<(f32, f32)> {
    let mut marks = Vec::new();
    for layer in scene.layers() {
        let place = layer.placement();
        for (rect, style) in layer.quads.rects().iter().zip(layer.quads.styles()) {
            let top = rect.y + place.offset[1];
            if style.fill == MARK && rect.w > 0.0 && (0.0..100.0).contains(&top) {
                marks.push((top, rect.x + place.offset[0], place.opacity));
            }
        }
    }
    marks.sort_by(|one, other| one.0.total_cmp(&other.0));
    marks
        .into_iter()
        .map(|(_, left, opacity)| (left, opacity))
        .collect()
}

fn mark() -> Element {
    row().size(10.0, ROW).background(MARK)
}

#[test]
fn what_follows_the_item_is_there_at_once() {
    let position = signal(0.0);
    let mut scene = open(position, |index| {
        let left = sprung(move || (index.get() % 7) as f32 * 10.0, Spring::default());
        mark().offset(move || [left.get(), 0.0])
    });
    show_row(&mut scene, position, 500);
    assert!(!animation::needs_frames());
    let left = |index: usize| ((index % 7) as f32 * 10.0, 1.0);
    assert_eq!(marks(&scene), (500..504).map(left).collect::<Vec<_>>());
}

#[test]
fn what_comes_with_the_item_is_there_at_once() {
    let position = signal(0.0);
    let mut scene = open(position, |index| {
        let is_even = move || index.get().is_multiple_of(2);
        row()
            .height(ROW)
            .child(show(is_even, || mark().transition(Transition::fade())))
    });
    for index in [500, 701, 40] {
        show_row(&mut scene, position, index);
        assert!(!animation::needs_frames(), "at {index}");
        assert_eq!(marks(&scene), [(0.0, 1.0), (0.0, 1.0)], "at {index}");
    }
}

#[test]
fn what_follows_a_measured_part_of_the_item_is_there_at_once() {
    let position = signal(0.0);
    let mut scene = open(position, |index| {
        let (size, width) = (signal([0.0; 2]), signal(0.0));
        effect(move || spring(width, size.get()[0], Spring::default()));
        let wide = move || 10.0 + (index.get() % 7) as f32 * 10.0;
        let under = row().absolute().left(0.0).size(10.0, ROW).background(MARK);
        let under = under.offset(move || [width.get(), 0.0]);
        row()
            .height(ROW)
            .child(row().width(wide).measure(size))
            .child(under)
    });
    show_row(&mut scene, position, 500);
    animation::advance(5.0);
    assert!(!animation::needs_frames(), "its rows are all there");
    show_row(&mut scene, position, 701);
    assert!(!animation::needs_frames());
    let left = |index: usize| (10.0 + (index % 7) as f32 * 10.0, 1.0);
    assert_eq!(marks(&scene), (701..705).map(left).collect::<Vec<_>>());
}

#[test]
fn a_header_that_stays_at_the_top_is_there_at_once() {
    let position = signal(0.0);
    let sections = (0..200).map(|_| Section {
        header_height: ROW,
        row_heights: vec![ROW; 4],
    });
    let rows = section_list(sections, |entry| {
        let section = move || match entry.get() {
            SectionRow::Header { section } | SectionRow::Item { section, .. } => section,
        };
        let left = sprung(move || (section() % 7) as f32 * 10.0, Spring::default());
        mark().offset(move || [left.get(), 0.0])
    });
    let mut scene = Scene::new();
    let rows = rows.sticky_headers().position(position).fill();
    mount(&mut scene, rows, 100.0, 100.0, 1.0);
    flush(&mut scene);
    for section in [10, 25, 99] {
        show_row(&mut scene, position, section * 5 + 2);
        assert!(!animation::needs_frames(), "at {section}");
        let left = (section % 7) as f32 * 10.0;
        assert!(marks(&scene).contains(&(left, 1.0)), "at {section}");
    }
}

#[test]
fn a_change_of_the_item_itself_still_moves() {
    let (position, is_far) = (signal(0.0), signal(false));
    let mut scene = open(position, move |_| {
        let target = move || if is_far.get() { 50.0 } else { 0.0 };
        let left = sprung(target, Spring::default());
        mark().offset(move || [left.get(), 0.0])
    });
    is_far.set(true);
    flush(&mut scene);
    assert!(animation::needs_frames());
}

#[test]
fn what_is_outside_of_the_row_still_moves() {
    let (position, line) = (signal(0.0), signal(0.0_f32));
    let mut scene = open(position, move |index| {
        effect(move || {
            if index.get().is_multiple_of(100) {
                spring(line, index.get() as f32, Spring::default());
            }
        });
        mark()
    });
    show_row(&mut scene, position, 500);
    assert!(animation::needs_frames());
    assert!(line.get() < 500.0);
}
