use std::collections::HashSet;
use std::time::Instant;

use aratu_scene::{Layer, Scene};

use crate::element::source::Source;
use crate::host::testing;
use crate::host::{access, flush, memory};
use crate::{Element, Rgba, Stack, animation, column, mount, row, scroll, signal, stack, text};

const GRAY: Rgba = Rgba::rgb(230, 230, 230);

fn flush(scene: &mut Scene) {
    flush::flush(scene, 400.0, 800.0, 2.0);
}

fn settle(scene: &mut Scene) {
    flush(scene);
    while animation::advance(1.0 / 60.0) {
        flush(scene);
    }
    flush(scene);
    if let Some(due) = testing::compact_due() {
        std::thread::sleep(due.saturating_duration_since(Instant::now()));
        flush(scene);
    }
}

fn page(rows: u32) -> Element {
    match rows {
        0 => column().fill().child(text("Home")),
        rows => scroll().fill().children((0..rows).map(|at| {
            row()
                .padding(8.0)
                .background(GRAY)
                .child(text(format!("Row {at} of a long screen")))
        })),
    }
}

fn ids() -> HashSet<u64> {
    access::elements()
        .iter()
        .map(|element| element.id)
        .collect()
}

#[test]
fn a_large_screen_that_left_gives_its_slots_back() {
    let nav = Stack::new(0_u32);
    let mut scene = Scene::new();
    mount(&mut scene, stack(nav, page), 400.0, 800.0, 2.0);
    settle(&mut scene);
    let home = memory::memory_use(&scene);
    nav.push(2_000);
    settle(&mut scene);
    let large = memory::memory_use(&scene);
    nav.pop();
    settle(&mut scene);
    let back = memory::memory_use(&scene);

    assert!(large.nodes > 4_000 && large.labels > 2_000, "{large:?}");
    assert_eq!((back.nodes, back.labels), (home.nodes, home.labels));
    assert!(back.columns <= home.columns, "{back:?} and {home:?}");
    assert!(
        back.label_bytes <= home.label_bytes,
        "{back:?} and {home:?}"
    );
    assert_eq!(back.layer_bytes, home.layer_bytes);
}

#[test]
fn a_screen_with_many_panes_that_left_gives_their_slots_back() {
    let (nav, slide) = (Stack::new(0_u32), signal(0.0));
    let mut scene = Scene::new();
    let faded = move |_| {
        let shine = row().size(20.0, 4.0).background(GRAY);
        shine.offset(move || [slide.get(), 0.0])
    };
    let page = move |rows| column().fill().children((0..rows).map(faded));
    mount(&mut scene, stack(nav, page), 400.0, 800.0, 2.0);
    settle(&mut scene);
    let home = memory::memory_use(&scene);
    for _ in 0..2 {
        nav.push(1_500);
        settle(&mut scene);
        let large = memory::memory_use(&scene);
        slide.set(30.0);
        flush(&mut scene);
        let is_moved = |layer: &Layer| layer.placement().offset[0] == 30.0;
        let moved = scene
            .layers()
            .iter()
            .filter(|layer| is_moved(layer))
            .count();
        slide.set(0.0);
        nav.pop();
        settle(&mut scene);
        let back = memory::memory_use(&scene);
        assert!(large.panes > 1_500 && moved == 1_500, "{large:?}, {moved}");
        assert_eq!(back.panes, home.panes);
    }
}

#[test]
fn what_left_is_never_named_by_what_came_in_its_slots() {
    let nav = Stack::new(0_u32);
    let mut scene = Scene::new();
    mount(&mut scene, stack(nav, page), 400.0, 800.0, 2.0);
    settle(&mut scene);
    let home = ids();
    nav.push(2_000);
    settle(&mut scene);
    let first = &ids() - &home;
    nav.pop();
    settle(&mut scene);
    nav.push(2_000);
    settle(&mut scene);
    let second = &ids() - &home;

    assert!(first.len() > 10 && second.len() == first.len());
    assert!(first.is_disjoint(&second), "an id of one is the other's");
}

#[test]
fn an_element_is_handed_from_one_call_to_the_next_by_its_address() {
    assert_eq!(size_of::<Element>(), size_of::<usize>());
    let only_in_development = size_of::<Source>();
    let size = size_of_val(&*column()) - only_in_development;
    assert!(size <= 352, "{size}: a new one is written as a whole");
}
