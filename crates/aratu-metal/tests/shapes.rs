//! Checks what Core Animation draws of the shapes of a track, in the time that the app sleeps.
#![cfg(target_os = "macos")]

use std::sync::{Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use aratu_metal::{LayerOffscreen, LayerTree};
use aratu_scene::{
    Image, ImageStyle, LayerId, LineCap, LineJoin, OutlineStep, Placement, Rect, Rgba, Scene,
    ShapeKind, ShapeStep, ShapeTrack, ShapeTracks, Track,
};

const SIDES: [u32; 2] = [120, 40];
const STEP: Duration = Duration::from_secs(2);
const STEPS: usize = 5;
const BLUE: Rgba = Rgba::rgb(0, 0, 255);
const RED: Rgba = Rgba::rgb(255, 0, 0);

static TURN: Mutex<()> = Mutex::new(());

struct Stage {
    tree: LayerTree,
    target: LayerOffscreen,
    scene: Scene,
    layer: LayerId,
    _turn: MutexGuard<'static, ()>,
}

struct Shown(Vec<u8>);

impl Shown {
    fn at(&self, x: usize, y: usize) -> Rgba {
        let from = (y * SIDES[0] as usize + x) * 4;
        Rgba(self.0[from..from + 4].try_into().expect("four channels"))
    }
}

fn seconds_ago(seconds: u64) -> Instant {
    let start = Instant::now().checked_sub(Duration::from_secs(seconds));
    start.expect("a Mac that runs for longer")
}

fn track(start: Instant) -> Track {
    Track::new(start, STEP, [Placement::default(); STEPS])
}

impl Stage {
    fn open() -> Option<Self> {
        let turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
        let tree = LayerTree::new();
        let target = LayerOffscreen::new(&tree, SIDES[0], SIDES[1], 1.0).ok()?;
        let mut scene = Scene::new();
        let layer = scene.push_layer();
        Some(Self {
            tree,
            target,
            scene,
            layer,
            _turn: turn,
        })
    }

    fn show(&mut self) -> Shown {
        self.tree.sync(&mut self.scene, 1.0);
        Shown(self.target.screenshot(&mut self.tree, Rgba::WHITE))
    }

    // As it is after five seconds, between the third and the fourth of the steps.
    fn play(&mut self, kind: ShapeKind, steps: [ShapeStep; STEPS]) -> Shown {
        let shape = ShapeTrack {
            kind,
            steps: steps.into(),
        };
        let shapes = ShapeTracks {
            room: [120.0, 40.0],
            shapes: vec![shape],
        };
        let track = track(seconds_ago(5)).with_shapes(shapes);
        self.scene.play_track(self.layer, track);
        self.show()
    }
}

fn square([left, top]: [f32; 2], side: f32) -> [OutlineStep; 5] {
    let (right, bottom) = (left + side, top + side);
    [
        OutlineStep::Move([left, top]),
        OutlineStep::Line([right, top]),
        OutlineStep::Line([right, bottom]),
        OutlineStep::Line([left, bottom]),
        OutlineStep::Close,
    ]
}

fn step(outline: &[OutlineStep], color: Rgba) -> ShapeStep {
    ShapeStep {
        outline: outline.into(),
        color,
        width: 0.0,
        dash_offset: 0.0,
    }
}

const FILL: ShapeKind = ShapeKind::Fill { is_even_odd: false };

#[test]
fn shapes_are_in_the_place_of_the_picture_until_the_app_is_back() {
    let Some(mut stage) = Stage::open() else {
        return;
    };
    let red = Image::new(1, 1, RED.0).expect("a pixel");
    let red = ImageStyle::new(stage.scene.images.insert(red).slot(), [0, 0, 1, 1]);
    let place = Rect::new(0.0, 0.0, 20.0, 20.0);
    stage.scene[stage.layer].pictures.insert(place, red);
    assert_eq!(stage.show().at(5, 5), RED);

    let steps: [f32; STEPS] = [0.0, 20.0, 40.0, 60.0, 80.0];
    let steps = steps.map(|left| step(&square([left, 0.0], 20.0), BLUE));
    let shapes = ShapeTracks {
        room: [120.0, 10.0],
        shapes: vec![ShapeTrack {
            kind: FILL,
            steps: steps.into(),
        }],
    };
    let places = [Placement::default(); STEPS];
    for track in [
        track(seconds_ago(5)),
        Track::repeating(seconds_ago(13), STEP, places),
    ] {
        let track = track.with_shapes(shapes.clone());
        stage.scene.play_track(stage.layer, track);
        let shown = stage.show();
        let row = [5, 49, 51, 69, 71].map(|x| shown.at(x, 5));
        let white = Rgba::WHITE;
        assert_eq!(row, [white, white, BLUE, BLUE, white], "after five seconds");
        assert_eq!(shown.at(60, 15), white, "cut at the edge of the box");
    }

    stage.scene[stage.layer].place(Placement::default());
    let shown = stage.show();
    assert_eq!([shown.at(5, 5), shown.at(60, 5)], [RED, Rgba::WHITE]);
}

#[test]
fn shapes_need_no_track_and_leave_with_their_layer() {
    let Some(mut stage) = Stage::open() else {
        return;
    };
    for (left, color) in [(10.0, BLUE), (60.0, RED)] {
        let shape = ShapeTrack {
            kind: FILL,
            steps: vec![step(&square([left, 10.0], 20.0), color)],
        };
        stage.scene[stage.layer].set_shapes(Some(ShapeTracks {
            room: [120.0, 40.0],
            shapes: vec![shape],
        }));
        let shown = stage.show();
        let seen = [15, 65].map(|x| shown.at(x, 20) == color);
        assert_eq!(seen, [left < 50.0, left > 50.0]);
    }
    let steps = [RED, RED, BLUE, BLUE, RED].map(|color| step(&square([0.0; 2], 9.0), color));
    let shown = stage.play(FILL, steps);
    assert_eq!([shown.at(4, 4), shown.at(65, 20)], [BLUE, Rgba::WHITE]);
    stage.scene.remove_layer(stage.layer);
    assert_eq!(stage.show().at(4, 4), Rgba::WHITE);
}

#[test]
fn a_layer_with_nothing_in_it_yet_has_its_shapes() {
    let Some(mut stage) = Stage::open() else {
        return;
    };
    stage.show();
    let unseen = step(&[], BLUE);
    let seen = step(&square([30.0, 10.0], 20.0), BLUE);
    let steps = [unseen.clone(), unseen, seen.clone(), seen.clone(), seen];
    assert_eq!(stage.play(FILL, steps).at(40, 20), BLUE);
}

#[test]
fn an_outline_with_other_commands_is_there_at_once() {
    let Some(mut stage) = Stage::open() else {
        return;
    };
    let triangle = [
        OutlineStep::Move([60.0, 0.0]),
        OutlineStep::Line([100.0, 0.0]),
        OutlineStep::Line([100.0, 40.0]),
        OutlineStep::Close,
    ];
    let before = step(&square([10.0, 10.0], 20.0), BLUE);
    let after = step(&triangle, BLUE);
    let steps = [before.clone(), before, after.clone(), after.clone(), after];
    let shown = stage.play(FILL, steps);
    assert_eq!([shown.at(20, 20), shown.at(95, 5)], [Rgba::WHITE, BLUE]);
}

#[test]
fn a_hole_is_there_if_the_rule_says_so() {
    let Some(mut stage) = Stage::open() else {
        return;
    };
    let outline = [square([10.0, 5.0], 30.0), square([20.0, 15.0], 10.0)].concat();
    for (is_even_odd, inside) in [(false, BLUE), (true, Rgba::WHITE)] {
        let steps = [RED, RED, BLUE, BLUE, RED].map(|color| step(&outline, color));
        let shown = stage.play(ShapeKind::Fill { is_even_odd }, steps);
        assert_eq!([shown.at(12, 20), shown.at(25, 20)], [BLUE, inside]);
    }
}

#[test]
fn a_line_has_its_ends_its_width_and_its_dashes() {
    let Some(mut stage) = Stage::open() else {
        return;
    };
    let outline = [
        OutlineStep::Move([20.0, 20.0]),
        OutlineStep::Line([100.0, 20.0]),
    ];
    let line = |cap: LineCap, dashes: &[f32]| ShapeKind::Line {
        cap,
        join: LineJoin::Round,
        miter: 4.0,
        dashes: dashes.into(),
    };
    let wide = |width: f32, dash_offset: f32| ShapeStep {
        width,
        dash_offset,
        ..step(&outline, BLUE)
    };
    let grows = [2.0, 2.0, 8.0, 12.0, 40.0].map(|width| wide(width, 0.0));
    for (cap, [middle, corner]) in [
        (LineCap::Butt, [false, false]),
        (LineCap::Round, [true, false]),
        (LineCap::Square, [true, true]),
    ] {
        let shown = stage.play(line(cap, &[]), grows.clone());
        let is_blue = |x, y| shown.at(x, y) == BLUE;
        assert!(is_blue(60, 16) && !is_blue(60, 13), "10 points wide");
        assert_eq!([is_blue(17, 20), is_blue(15, 15)], [middle, corner]);
    }
    for (offset, is_dash) in [(0.0, [true, false, true]), (20.0, [false, true, false])] {
        let moves = [0.0, 0.0, 1.0, 1.0, 0.0].map(|part| wide(10.0, offset * part));
        let shown = stage.play(line(LineCap::Butt, &[20.0, 20.0]), moves);
        assert_eq!([30, 50, 70].map(|x| shown.at(x, 20) == BLUE), is_dash);
    }
}
