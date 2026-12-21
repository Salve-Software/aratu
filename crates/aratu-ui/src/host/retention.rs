use super::*;
use crate::{scroll, text};
use std::time::Instant;

fn capacity() -> usize {
    with(|host| {
        host.labels
            .iter()
            .flatten()
            .map(|label| {
                label.glyphs.capacity() * size_of::<(GlyphId, Rect)>()
                    + label.pictures.capacity() * size_of::<(aratu_scene::PictureId, Rect)>()
                    + label.content.capacity()
            })
            .sum()
    })
}

fn mount_labels(scene: &mut Scene, count: usize) -> Signal<Vec<usize>> {
    let keys = signal((0..count).collect::<Vec<_>>());
    let root = scroll().fill().each(
        move || keys.get(),
        |key| *key,
        move |key| {
            let content = if key < count {
                "abcd".repeat(128)
            } else {
                "Hi".to_owned()
            };
            text(content).font_size(14.0)
        },
    );
    mount(scene, root);
    flush(scene, 432.0, 900.0, 2.0);
    keys
}

#[test]
#[ignore = "reports label capacity and elapsed time for bench/retention.py"]
fn measure_label_capacity() {
    for count in [100, 1000] {
        let mut scene = Scene::new();
        let keys = mount_labels(&mut scene, count);
        let long = capacity();
        let start = Instant::now();
        keys.set(Vec::new());
        flush(&mut scene, 432.0, 900.0, 2.0);
        let clear = start.elapsed().as_secs_f64() * 1e3;
        let vacant = capacity();
        let start = Instant::now();
        keys.set((count..2 * count).collect());
        flush(&mut scene, 432.0, 900.0, 2.0);
        let replace = start.elapsed().as_secs_f64() * 1e3;
        let short = capacity();
        assert_eq!(
            scene
                .layers()
                .iter()
                .map(|layer| layer.glyphs.len())
                .sum::<usize>(),
            2 * count
        );
        println!(
            "\n{{\"labels_{count}\":{{\"long_bytes\":{long},\"vacant_bytes\":{vacant},\"short_bytes\":{short},\"clear_ms\":{clear:.3},\"remount_ms\":{replace:.3}}}}}"
        );
    }
}

#[test]
fn vacant_slots_release_large_labels() {
    let mut scene = Scene::new();
    let keys = mount_labels(&mut scene, 2);
    assert!(capacity() > 8192);
    keys.set(Vec::new());
    flush(&mut scene, 432.0, 900.0, 2.0);
    assert_eq!(capacity(), 0, "oversized buffers left with their labels");
    keys.set(vec![2, 3]);
    flush(&mut scene, 432.0, 900.0, 2.0);
    assert!(capacity() < 8192);
    assert_eq!(with(|host| host.labels.len()), 2, "slot indices are reused");
}

#[test]
fn vacant_slots_keep_small_labels_for_reuse() {
    let mut scene = Scene::new();
    let keys = mount_labels(&mut scene, 1);
    keys.set(vec![1]);
    flush(&mut scene, 432.0, 900.0, 2.0);
    let small = capacity();
    assert!(small > 0);
    keys.set(Vec::new());
    flush(&mut scene, 432.0, 900.0, 2.0);
    assert_eq!(capacity(), small);
}

#[test]
fn a_long_label_does_not_evict_its_small_neighbor() {
    let mut scene = Scene::new();
    let keys = mount_labels(&mut scene, 1);
    keys.set(vec![0, 1]);
    flush(&mut scene, 432.0, 900.0, 2.0);
    keys.set(vec![1]);
    flush(&mut scene, 432.0, 900.0, 2.0);
    assert_eq!(with(|host| host.labels.iter().flatten().count()), 1);
    assert_eq!(
        scene
            .layers()
            .iter()
            .map(|layer| layer.glyphs.len())
            .sum::<usize>(),
        2
    );
    keys.set(vec![0, 1]);
    flush(&mut scene, 432.0, 900.0, 2.0);
    assert_eq!(with(|host| host.labels.len()), 2);
    assert_eq!(
        scene
            .layers()
            .iter()
            .map(|layer| layer.glyphs.len())
            .sum::<usize>(),
        514
    );
}
