//! Pages that slide over one another, as a stack of them does when one opens and closes.

use aratu_scene::{LayerId, Placement, QuadStyle, Rect, Rgba, ScrollView, Track};

use crate::window::{HEIGHT, REFRESH, TILE_PIXELS, WIDTH, Window};

const STEPS: u32 = 20;
const WHOLE_PIXELS_ABOVE: f32 = 16.0;
const WHOLE_PIXELS_BELOW: f32 = -4.0;
const TITLE_ROWS: u32 = 64;
const LIST_PIXELS: u64 = (WIDTH * (HEIGHT - TITLE_ROWS)) as u64;
const PAGE_PIXELS: u64 = TILE_PIXELS + LIST_PIXELS;
const SHADE: f32 = 0.3;

pub(crate) struct Stack {
    pub(crate) window: Window,
    below: [LayerId; 2],
    shade: LayerId,
    pub(crate) above: [LayerId; 2],
}

pub(crate) fn whole() -> Rect {
    Rect::new(0.0, 0.0, WIDTH as f32, HEIGHT as f32)
}

fn add_page_with_a_list(window: &mut Window, color: Rgba) -> [LayerId; 2] {
    let [page, list] = [(); 2].map(|()| window.scene.push_layer());
    let ink = QuadStyle::fill(Rgba::BLACK).radius(3.0);
    window.scene[page]
        .quads
        .insert(whole(), QuadStyle::fill(color));
    window.scene[page]
        .quads
        .insert(Rect::new(20.0, 20.0, 120.0, 24.0), ink);
    for at in 0..30 {
        let row = Rect::new(20.0, 70.0 + 40.0 * at as f32, 260.0, 30.0);
        window.scene[list].quads.insert(row, ink);
    }
    window.scene[list].set_clip(Some(list_clip(0.0).into()));
    [page, list]
}

pub(crate) fn list_clip(x: f32) -> Rect {
    let top = TITLE_ROWS as f32;
    Rect::new(x, top, WIDTH as f32, HEIGHT as f32 - top)
}

fn moved(x: f32, clip: Option<Rect>) -> Placement {
    Placement {
        offset: [x, 0.0],
        clip: clip.map(Rect::into),
        ..Placement::default()
    }
}

impl Stack {
    pub(crate) fn new() -> Self {
        let mut window = Window::new();
        let below = add_page_with_a_list(&mut window, Rgba::rgb(230, 230, 240));
        let shade = window.scene.push_layer();
        let black = QuadStyle::fill(Rgba::BLACK);
        window.scene[shade].quads.insert(whole(), black);
        window.scene[shade].set_opacity(0.0);
        let above = add_page_with_a_list(&mut window, Rgba::rgb(250, 240, 230));
        let mut stack = Self {
            window,
            below,
            shade,
            above,
        };
        stack.place_above(WIDTH as f32);
        stack
    }

    fn place_above(&mut self, x: f32) {
        let [page, list] = self.above;
        self.window.scene[page].place(moved(x, None));
        self.window.scene[list].place(moved(x, Some(list_clip(x))));
    }

    fn slide_both_on_tracks(&mut self, opens: bool) {
        let start = self.window.now + REFRESH;
        let track = |place: &dyn Fn(f32) -> Placement| {
            let steps = (0..=STEPS).map(|step| if opens { step } else { STEPS - step });
            let places: Vec<_> = steps.map(|step| place(step as f32)).collect();
            Track::new(start, REFRESH, places)
        };
        let list = |x: f32| moved(x, Some(list_clip(x)));
        let above = |step: f32| WIDTH as f32 - WHOLE_PIXELS_ABOVE * step;
        let tracks = [
            (
                self.below[0],
                track(&|step| moved(WHOLE_PIXELS_BELOW * step, None)),
            ),
            (
                self.below[1],
                track(&|step| list(WHOLE_PIXELS_BELOW * step)),
            ),
            (
                self.shade,
                track(&|step| Placement {
                    opacity: SHADE * step / STEPS as f32,
                    ..Placement::default()
                }),
            ),
            (self.above[0], track(&|step| moved(above(step), None))),
            (self.above[1], track(&|step| list(above(step)))),
        ];
        for (layer, track) in tracks {
            self.window.scene.play_track(layer, track);
        }
    }

    fn open(&mut self) -> Vec<u64> {
        self.slide_both_on_tracks(true);
        let drawn = self.play_and_rest();
        self.hide_below();
        drawn
    }

    fn hide_below(&mut self) {
        for layer in self.below {
            let layer = &mut self.window.scene[layer];
            layer.place(Placement {
                opacity: 0.0,
                ..layer.placement()
            });
        }
        self.window.frame();
    }

    fn close(&mut self) -> Vec<u64> {
        self.slide_both_on_tracks(false);
        self.play_and_rest()
    }

    fn play_and_rest(&mut self) -> Vec<u64> {
        let frames = 0..STEPS + 6;
        let mut drawn: Vec<_> = frames.map(|_| self.window.frame().0.pixels).collect();
        self.window.tree.rest().unwrap();
        self.window.expect_the_scene();
        drawn.push(self.window.frame().0.pixels);
        drawn
    }
}

fn expect_one_page_at_once(drawn: &[u64]) {
    let frames = drawn.iter().filter(|pixels| **pixels > 0).count();
    assert!(drawn.iter().sum::<u64>() <= PAGE_PIXELS, "{drawn:?}");
    assert_eq!(frames, 1, "{drawn:?}");
}

#[test]
fn a_page_that_opens_is_drawn_once_and_the_one_below_not_again() {
    let mut stack = Stack::new();
    stack.window.frame();
    stack.window.frame();
    expect_one_page_at_once(&stack.open());
}

#[test]
fn a_page_that_closes_is_not_drawn_again_and_the_one_below_once() {
    let mut stack = Stack::new();
    stack.window.frame();
    stack.open();
    expect_one_page_at_once(&stack.close());
}

#[test]
fn a_page_that_has_opened_needs_no_frame_when_the_app_rests() {
    let mut stack = Stack::new();
    for base in [stack.below[1], stack.above[1]] {
        let scrolls = [false, true];
        let list = Some(ScrollView { base, scrolls });
        stack.window.scene.set_scroll_view(base, list);
    }
    stack.window.frame();
    stack.slide_both_on_tracks(true);
    for _ in 0..STEPS + 6 {
        stack.window.frame();
    }
    for layer in [stack.below[0], stack.below[1], stack.shade] {
        stack.window.scene[layer].set_opacity(0.0);
    }
    stack.window.frame();
    let shown = |stack: &Stack| stack.window.tree.compositor().picture([WIDTH, HEIGHT]);
    let before = shown(&stack);
    assert!(!stack.window.tree.rest().unwrap());
    assert!(shown(&stack) == before);
}

// What a page has in layers of its own, as its buttons, goes with it. A stack of the app hides the page
// that another one covers with the last step of its slide.
#[test]
fn a_page_that_is_gone_at_the_end_of_its_slide_goes_there_in_one_piece() {
    let mut window = Window::new();
    let page = window.add_page();
    let mut layers = vec![page];
    for at in 0..8 {
        let button = window.scene.push_layer();
        let place = Rect::new(20.0, 30.0 + 50.0 * at as f32, 80.0, 30.0);
        let ink = QuadStyle::fill(Rgba::BLACK).radius(8.0);
        window.scene[button].quads.insert(place, ink);
        layers.push(button);
    }
    window.frame();
    window.frame();
    let places = (0..=STEPS).map(|step| Placement {
        opacity: if step < STEPS { 1.0 } else { 0.0 },
        ..moved(WHOLE_PIXELS_BELOW * step as f32, None)
    });
    let places: Vec<_> = places.collect();
    let slide = Track::new(window.now + REFRESH, REFRESH, places).cut_after([STEPS - 1]);
    for layer in layers {
        window.scene.play_track(layer, slide.clone());
    }
    let works: Vec<_> = (0..STEPS + 3).map(|_| window.frame().0).collect();
    let drawn: Vec<_> = works.iter().map(|work| work.pixels).collect();
    let groups: Vec<_> = works.iter().map(|work| work.groups).collect();
    assert!(
        groups.iter().all(|groups| *groups <= 2),
        "{groups:?}, {drawn:?}"
    );
    assert_eq!(drawn.iter().sum::<u64>(), 0, "{drawn:?}");
}

#[test]
fn a_page_moved_by_a_finger_takes_along_what_was_drawn_of_it() {
    let mut stack = Stack::new();
    stack.window.frame();
    stack.open();
    for step in 1..=10 {
        stack.place_above(12.0 * step as f32);
        assert_eq!(stack.window.frame().0.pixels, 0, "at step {step}");
    }
}

#[test]
fn what_leaves_the_window_before_the_rest_of_its_page_is_not_erased_from_it() {
    let mut window = Window::new();
    let page = window.scene.push_layer();
    let beside = window.scene.push_layer();
    let (paper, ink) = (Rgba::rgb(250, 240, 230), QuadStyle::fill(Rgba::BLACK));
    let [title, badge] = [20.0, 250.0].map(|x| Rect::new(x, 30.0, 60.0, 40.0));
    (window.scene[page].quads).insert(whole(), QuadStyle::fill(paper));
    window.scene[page].quads.insert(title, ink);
    window.scene[beside].quads.insert(badge, ink);
    window.frame();
    let place = |window: &mut Window, step: u32| {
        for layer in [page, beside] {
            window.scene[layer].set_offset([20.0 * step as f32, 0.0]);
        }
        window.frame().0.pixels
    };
    let drawn: Vec<_> = (1..=15).map(|step| place(&mut window, step)).collect();
    assert_eq!(drawn.iter().sum::<u64>(), 0, "{drawn:?}");
}
