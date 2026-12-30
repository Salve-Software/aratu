use std::time::Instant;

use aratu_scene::Scene;
use aratu_shell::Access;

use crate::host::{access, baking, flush, gestures, testing};
use crate::{
    Element, Headless, Node, Rgba, Section, SectionRow, Signal, clock, column, fling, mount, row,
    section_list, signal, text,
};

const VIEW: (f32, f32) = (200.0, 300.0);
const SECTION: f64 = 170.0;

fn flush(scene: &mut Scene) {
    flush::flush(scene, VIEW.0, VIEW.1, 1.0);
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

fn read(label: &str) -> Vec<Access> {
    let read = access::elements().into_iter();
    read.filter(|access| access.label == label).collect()
}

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
fn a_header_at_the_top_is_as_tall_as_its_own_row() {
    let position = signal(0.0);
    let tall = |section: usize| 20.0 + (section % 3) as f32 * 10.0;
    let sections = (0..12).map(move |section| Section {
        header_height: tall(section),
        row_heights: vec![40.0; 5],
    });
    let list = section_list(sections, |entry| {
        let said = move || match entry.get() {
            SectionRow::Header { section } => format!("Section {section}"),
            SectionRow::Item { .. } => String::new(),
        };
        row().child(text(said)).on_tap(|| {})
    });
    let list = list.sticky_headers().position(position).fill();
    let mut scene = Scene::new();
    mount(&mut scene, list, VIEW.0, VIEW.1, 1.0);
    let mut top = 0.0;
    for section in 0..9 {
        scroll_to(&mut scene, position, top + 50.0);
        assert_eq!(shown(&format!("Section {section}")), [0.0, tall(section)]);
        top += f64::from(tall(section)) + 200.0;
    }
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
    let header = gestures::handlers::tappable_at(&scene, 50.0, 5.0).expect("the header");
    gestures::handlers::tap(header);
    assert_eq!(tapped.get(), Some(SectionRow::Header { section: 3 }));
}

fn tracks(scene: &Scene) -> Vec<(usize, Vec<f32>)> {
    let layers = scene.layers().iter().enumerate();
    let moving = layers.filter_map(|(at, layer)| Some((at, layer.track()?)));
    let heights = moving.map(|(at, track)| {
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
    assert!(baking::bake(&mut scene), "the fling is baked");
    let tracks = tracks(&scene);
    let moved = |places: &Vec<f32>| places[0] - places[places.len() - 1];
    let list = tracks
        .iter()
        .max_by(|a, b| moved(&a.1).total_cmp(&moved(&b.1)));
    let (list, rows) = list.expect("the list moves");
    let stuck = |places: &Vec<f32>| -> Vec<f32> {
        let section = SECTION as f32;
        let above = ((places[0] - rows[0]) / section).floor() * section;
        let along = places.iter().zip(rows);
        along.map(|(place, row)| place - row - above).collect()
    };
    let top = tracks.iter().filter(|(layer, _)| layer != list);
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

    baking::unbake_at(start);
    flush(&mut scene);
    for step in 1..rows.len() {
        testing::coast(1.0 / 120.0);
        flush(&mut scene);
        let top = access::elements()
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

fn is_header_at_the_top(scene: &Scene) -> bool {
    let mut layers = scene.layers().iter();
    layers.any(|layer| {
        let [_, down] = layer.placement_at(clock::now()).offset;
        let headers = layer.quads.rects().iter().filter(|rect| rect.h == 20.0);
        let mut tops = headers.map(|rect| rect.y + down);
        tops.any(|top| (-19.0..=1.0).contains(&top))
    })
}

#[test]
fn each_header_is_there_as_it_comes_to_the_top_of_a_list_that_was_thrown() {
    for ahead in [0.0, 600.0] {
        let (position, tapped) = (signal(0.0), signal(None));
        let list = move || sections(true, position, tapped);
        let mut app = Headless::new(VIEW.0, VIEW.1, 1.0, list);
        app.set_drawn_ahead([0.0, ahead]);
        fling(position, 1_500.0);
        for frame in 0..200 {
            app.play(1.0 / 120.0);
            assert!(is_header_at_the_top(app.scene()), "in frame {frame}");
        }
        assert!(position.get() > 2.0 * SECTION, "{}", position.get());
    }
}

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

#[test]
fn a_list_described_again_with_no_sections_has_no_header_at_its_top() {
    let list = |count: usize| {
        let sections = (0..count).map(|_| Section {
            header_height: 20.0,
            row_heights: vec![30.0; 5],
        });
        let list = section_list(sections, |entry| text(move || format!("{:?}", entry.get())));
        list.sticky_headers().fill()
    };
    let shown = Node::new(list(2));
    let mut app = Headless::new(VIEW.0, VIEW.1, 1.0, move || column().node(shown));
    app.settle();
    assert!(!app.read().is_empty());
    shown.describe(list(0));
    app.settle();
    assert!(app.read().is_empty(), "{:?}", app.read());
}
