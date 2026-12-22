//! Headers of a `section_list` that stay at its top while their section is there.

use std::time::Instant;

use aratu_scene::Scene;
use aratu_shell::Access;

use crate::host::{access, baking, gestures, placing, testing};
use crate::{Element, Rgba, Section, SectionRow, Signal, mount, row, section_list, signal, text};

const VIEW: (f32, f32) = (200.0, 300.0);
/// A header of 20 points and five rows of 30: a section takes 170 points.
const SECTION: f64 = 170.0;

fn flush(scene: &mut Scene) {
    placing::flush(scene, VIEW.0, VIEW.1, 1.0);
}

fn sections(sticky: bool, position: Signal<f64>, tapped: Signal<Option<SectionRow>>) -> Element {
    let sections = (0..500).map(|_| Section {
        header_height: 20.0,
        row_heights: vec![30.0; 5],
    });
    let list = section_list(sections, move |entry| {
        let said = move || match entry.get() {
            SectionRow::Header { section } => format!("Section {section}"),
            SectionRow::Item { section, index } => format!("Item {section}.{index}"),
        };
        row()
            .background(Rgba::WHITE)
            .child(text(said))
            .on_tap(move || tapped.set(Some(entry.get())))
    });
    let list = if sticky { list.sticky_headers() } else { list };
    list.position(position).fill()
}

fn open(sticky: bool) -> (Scene, Signal<f64>, Signal<Option<SectionRow>>) {
    let (position, tapped) = (signal(0.0), signal(None));
    let mut scene = Scene::new();
    mount(
        &mut scene,
        sections(sticky, position, tapped),
        VIEW.0,
        VIEW.1,
        1.0,
    );
    flush(&mut scene);
    (scene, position, tapped)
}

fn scroll_to(scene: &mut Scene, position: Signal<f64>, to: f64) {
    position.set(to);
    flush(scene);
    flush(scene);
}

/// The elements read as `label`.
fn read(label: &str) -> Vec<Access> {
    let read = access::access().into_iter();
    read.filter(|access| access.label == label).collect()
}

/// Where the one element read as `label` shows: its top and its height.
fn shown(label: &str) -> [f32; 2] {
    let read = read(label);
    assert_eq!(read.len(), 1, "{label} is read once");
    [read[0].frame[1], read[0].frame[3]]
}

#[test]
fn the_header_of_the_section_at_the_top_stays_there() {
    let (mut scene, position, _) = open(true);
    scroll_to(&mut scene, position, 3.0 * SECTION + 50.0);
    assert_eq!(shown("Section 3"), [0.0, 20.0]);
    assert_eq!(shown("Section 4"), [120.0, 20.0]);
    assert_eq!(shown("Item 3.1"), [0.0, 30.0], "under the header");

    scroll_to(&mut scene, position, 20.0 * SECTION + 100.0);
    assert_eq!(shown("Section 20"), [0.0, 20.0], "far down, and back up");
    scroll_to(&mut scene, position, 2.0 * SECTION + 1.0);
    assert_eq!(shown("Section 2"), [0.0, 20.0]);
}

#[test]
fn the_next_header_pushes_it_on() {
    let (mut scene, position, _) = open(true);
    scroll_to(&mut scene, position, 4.0 * SECTION - 10.0);
    assert_eq!(shown("Section 4"), [10.0, 20.0]);
    assert_eq!(shown("Section 3"), [0.0, 10.0], "half out of sight");
    scroll_to(&mut scene, position, 4.0 * SECTION);
    assert_eq!(shown("Section 4"), [0.0, 20.0]);
    assert!(read("Section 3").is_empty(), "gone");
}

#[test]
fn without_them_headers_scroll_with_their_rows() {
    let (mut scene, position, _) = open(false);
    scroll_to(&mut scene, position, 3.0 * SECTION + 50.0);
    assert!(read("Section 3").is_empty());
    assert_eq!(shown("Section 4"), [120.0, 20.0]);
}

#[test]
fn a_tap_on_the_header_at_the_top_is_one_on_its_section() {
    let (mut scene, position, tapped) = open(true);
    scroll_to(&mut scene, position, 3.0 * SECTION + 50.0);
    let header = gestures::listeners::tappable_at(&scene, 50.0, 5.0).expect("the header");
    gestures::listeners::tap(header);
    assert_eq!(tapped.get(), Some(SectionRow::Header { section: 3 }));
}

/// The layers on tracks, with how far down each is told to be at every step.
fn told(scene: &Scene) -> Vec<(usize, Vec<f32>)> {
    let layers = scene.layers().iter().enumerate();
    let tracks = layers.filter_map(|(at, layer)| Some((at, layer.track()?)));
    let heights = tracks.map(|(at, track)| {
        let places = track.places().iter();
        (at, places.map(|place| place.offset[1]).collect())
    });
    heights.collect()
}

#[test]
fn a_throw_tells_the_scene_how_the_header_stays_and_frames_keep_it_there() {
    let (mut scene, position, _) = open(true);
    scroll_to(&mut scene, position, 3.0 * SECTION + 50.0);
    testing::drag_begin(&scene, 100.0, 250.0, 0.0);
    for step in 1..=5 {
        testing::drag_move(100.0, 250.0 - 40.0 * step as f32, 0.01 * f64::from(step));
        flush(&mut scene);
    }
    assert!(testing::drag_end(0.05), "it coasts");

    let start = Instant::now();
    assert!(baking::bake(&mut scene), "the throw is told ahead");
    let told = told(&scene);
    let moved = |places: &Vec<f32>| places[0] - places[places.len() - 1];
    let list = told
        .iter()
        .max_by(|a, b| moved(&a.1).total_cmp(&moved(&b.1)));
    let (list, rows) = list.expect("the list moves");
    let stuck = |places: &Vec<f32>| -> Vec<f32> {
        let along = places.iter().zip(rows);
        along.map(|(place, row)| place - row).collect()
    };
    let top = told.iter().filter(|(layer, _)| layer != list);
    let top = top
        .map(|(_, places)| stuck(places))
        .find(|by| by[0] > 0.5 && by[0] < 149.5);
    let top = top.expect("the header at the top goes along the list");
    assert!(
        top.windows(2).all(|pair| pair[1] >= pair[0] - 0.01),
        "{top:?}"
    );
    assert!(
        top.iter().all(|by| *by <= 150.01),
        "never past its section: {top:?}"
    );
    assert!(top[top.len() - 1] > 100.0, "it went along: {top:?}");

    baking::thaw_at(start);
    flush(&mut scene);
    for step in 1..rows.len() {
        testing::coast(1.0 / 120.0);
        flush(&mut scene);
        let top = access::access()
            .into_iter()
            .find(|access| access.scroll.is_none() && access.frame[1] <= 0.5);
        let top = top.expect("something at the top");
        assert!(
            top.label.starts_with("Section"),
            "{step}: {} at the top",
            top.label
        );
    }
}

/// How many layers that hold something move when the list scrolls a little within a section.
fn moving_layers(sticky: bool) -> usize {
    let (mut scene, position, _) = open(sticky);
    scroll_to(&mut scene, position, 352.0 * SECTION + 50.3);
    for layer in scene.layers_mut() {
        layer.take_offset_change();
    }
    scroll_to(&mut scene, position, 352.0 * SECTION + 54.1);
    let layers = scene.layers_mut().iter_mut();
    let moved = layers.filter_map(|layer| {
        let holds = !layer.quads.is_empty() || !layer.glyphs.is_empty();
        (layer.take_offset_change() && holds).then_some(())
    });
    moved.count()
}

#[test]
fn the_header_at_the_top_stands_still_in_the_scene() {
    assert_eq!(moving_layers(true), moving_layers(false));
}
