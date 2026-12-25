use aratu_scene::{Corners, LayerId, QuadStyle, Rect, Rgba, Scene};

use super::{BLUE, GREEN, RED, TestBackend, WHITE};

const CLEAR: Rgba = Rgba::TRANSPARENT;

fn scene_with_native_view(place: Rect, style: QuadStyle) -> (Scene, LayerId) {
    let mut scene = Scene::new();
    let [below, middle] = [(); 2].map(|()| scene.push_layer());
    let whole = Rect::new(0.0, 0.0, 40.0, 40.0);
    scene[below].quads.insert(whole, QuadStyle::fill(RED));
    let place = scene[middle].quads.insert(place, style);
    scene[middle].set_native_view(Some((3, place)));
    (scene, middle)
}

pub fn a_native_view_shows_through_a_hole_as_round_as_its_box<S: TestBackend>() {
    let Some(mut stage) = S::open(40, 40, 1.0) else {
        return;
    };
    let style = QuadStyle::default().radius(8.0).corners(Corners::TOP);
    let (mut scene, middle) = scene_with_native_view(Rect::new(10.0, 10.0, 20.0, 20.0), style);
    let own = Rect::new(8.0, 8.0, 10.0, 10.0);
    scene[middle].quads.insert(own, QuadStyle::fill(BLUE));
    stage.sync(&mut scene);
    let shot = stage.screenshot(WHITE);
    assert_eq!([shot.at(20, 20), shot.at(12, 12)], [RED, BLUE], "not yet");

    stage.set_hole(3, true);
    let shot = stage.screenshot(WHITE);
    assert_eq!(shot.at(20, 20), CLEAR);
    assert_eq!(shot.at(15, 15), CLEAR, "over what is the layer's own");
    assert_eq!(shot.at(9, 9), BLUE, "beside it");
    assert_eq!(shot.at(28, 11), RED, "outside of a round corner");
    assert_eq!(shot.at(29, 29), CLEAR, "a square one");
    assert_eq!(shot.at(31, 20), RED);

    stage.set_hole(3, false);
    assert_eq!(stage.screenshot(WHITE).at(20, 20), RED, "closed again");
}

pub fn what_is_over_a_native_view_covers_its_hole<S: TestBackend>() {
    let Some(mut stage) = S::open(40, 40, 1.0) else {
        return;
    };
    let (mut scene, _) =
        scene_with_native_view(Rect::new(10.0, 10.0, 20.0, 20.0), QuadStyle::default());
    let above = scene.push_layer();
    let half = QuadStyle::fill(Rgba::new(0, 0, 255, 128));
    scene[above]
        .quads
        .insert(Rect::new(20.0, 20.0, 20.0, 20.0), QuadStyle::fill(GREEN));
    scene[above]
        .quads
        .insert(Rect::new(0.0, 12.0, 14.0, 4.0), half);
    stage.sync(&mut scene);
    stage.set_hole(3, true);
    let shot = stage.screenshot(WHITE);
    assert_eq!([shot.at(15, 25), shot.at(25, 25)], [CLEAR, GREEN]);
    assert_eq!(shot.at(35, 35), GREEN);
    let Rgba([red, _, blue, alpha]) = shot.at(12, 14);
    assert_eq!([red, blue, alpha], [0, 128, 128], "half over nothing");
}

pub fn a_hole_fades_moves_and_is_cut_with_its_layer<S: TestBackend>() {
    let Some(mut stage) = S::open(40, 40, 1.0) else {
        return;
    };
    let (mut scene, middle) =
        scene_with_native_view(Rect::new(10.0, 10.0, 20.0, 20.0), QuadStyle::default());
    stage.set_hole(3, true);
    scene[middle].set_opacity(0.5);
    stage.sync(&mut scene);
    let Rgba([red, _, _, alpha]) = stage.screenshot(WHITE).at(20, 20);
    assert!(
        red.abs_diff(128) < 2 && alpha.abs_diff(128) < 2,
        "{red} {alpha}"
    );

    scene[middle].set_opacity(1.0);
    scene[middle].set_offset([5.0, -10.0]);
    scene[middle].set_clip(Some(Rect::new(0.0, 0.0, 40.0, 8.0).into()));
    stage.sync(&mut scene);
    let shot = stage.screenshot(WHITE);
    assert_eq!([shot.at(16, 2), shot.at(34, 7)], [CLEAR, CLEAR]);
    assert_eq!([shot.at(13, 2), shot.at(20, 9)], [RED, RED]);

    scene[middle].set_opacity(0.0);
    stage.sync(&mut scene);
    assert_eq!(stage.screenshot(WHITE).at(16, 2), RED, "nothing of it");
}
