use std::time::{Duration, Instant};

use aratu_scene::{LayerId, Rect, Scene, ScrollView};

use crate::clock;
use crate::host::{flush, gestures, scrolling, testing};
use crate::{
    Element, Headless, Rgba, Signal, column, horizontal_scroll, mount, row, scroll, show, signal,
};

fn strip(position: Signal<f64>) -> Element {
    horizontal_scroll()
        .position(position)
        .child(row().width(60.0).background(Rgba::BLACK))
        .child(row().width(80.0).background(Rgba::WHITE))
        .child(row().width(120.0).background(Rgba::BLACK))
}

fn nested(x: Signal<f64>, y: Signal<f64>) -> Element {
    scroll()
        .position(y)
        .fill()
        .child(strip(x).height(70.0).shrink(0.0))
        .child(row().height(400.0).background(Rgba::WHITE))
}

#[test]
fn horizontal_scrolling_only_changes_the_layer_offset() {
    let mut scene = Scene::new();
    let position = signal(0.0);
    mount(&mut scene, strip(position).fill(), 100.0, 80.0, 1.0);
    let layer = scene.hit_test(5.0, 4.0).unwrap().layer;
    scene[layer].quads.flush_rects(|_, _| {});
    scene[layer].quads.flush_styles(|_, _| {});
    assert!(scrolling::scroll_at(&scene, 25.0, 25.0, 65.0, 2.0));
    assert_eq!(flush::flush(&mut scene, 100.0, 80.0, 1.0), 0);
    assert_eq!(position.get(), 65.0);
    assert_eq!(scene[layer].offset(), [-65.0, 0.0]);
    assert!(!scene[layer].quads.is_dirty());
    let hit = scene.hit_test(5.0, 4.0).unwrap();
    assert_eq!(
        scene[layer].quads.style(hit.quad).unwrap().fill,
        Rgba::WHITE
    );
    assert!(scene.hit_test(110.0, 4.0).is_none());
    assert!(!scrolling::scroll_at(&scene, 110.0, 4.0, 10.0, 0.0));
}

#[test]
fn a_layer_tells_which_scroll_view_takes_it_along() {
    let mut scene = Scene::new();
    let is_long = signal(true);
    let box_of = |width: f32, height: f32| {
        let size = row().width(width).height(height).shrink(0.0);
        size.background(Rgba::BLACK)
    };
    let strip = horizontal_scroll().height(30.0).shrink(0.0);
    let strip = strip.child(box_of(60.0, 30.0));
    let strip = strip.child(show(is_long, move || box_of(80.0, 30.0)));
    let list = scroll().grow(1.0).child(strip).child(box_of(100.0, 400.0));
    let page = column().fill().child(box_of(100.0, 20.0)).child(list);
    mount(&mut scene, page, 100.0, 100.0, 1.0);
    let at = |scene: &Scene, y: f32| scene.hit_test(5.0, y).expect("a box").layer;
    let [header, strip, below] = [10.0, 30.0, 70.0].map(|y| at(&scene, y));
    assert_eq!(scene.scroll_view(header), None);
    let of_list = scene.scroll_view(below);
    let of_strip = Some(ScrollView {
        base: strip,
        scrolls: [true, false],
    });
    assert_eq!(scene.scroll_view(strip), of_strip);
    let base = of_list.expect("it is in the list").base;
    assert_eq!(scene[base].placement(), scene[below].placement());

    is_long.set(false);
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    assert_eq!(scene.scroll_view(strip), of_list, "all of the strip fits");
}

#[test]
fn horizontal_extent_includes_both_padding_edges() {
    let mut scene = Scene::new();
    let position = signal(500.0);
    mount(
        &mut scene,
        strip(position).padding(10.0).gap(5.0).fill(),
        100.0,
        80.0,
        1.0,
    );
    assert_eq!(position.get(), 190.0);
    flush::flush(&mut scene, 160.0, 80.0, 1.0);
    assert_eq!(position.get(), 130.0);
    position.set(-40.0);
    flush::flush(&mut scene, 160.0, 80.0, 1.0);
    assert_eq!(position.get(), 0.0);
}

#[test]
fn wheel_input_uses_the_matching_ancestor_and_intersects_clips() {
    let mut scene = Scene::new();
    let (x, y) = (signal(0.0), signal(0.0));
    mount(&mut scene, nested(x, y), 100.0, 100.0, 1.0);
    assert!(scrolling::scroll_at(&scene, 20.0, 20.0, 30.0, 1.0));
    assert!(scrolling::scroll_at(&scene, 20.0, 20.0, 1.0, 25.0));
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    assert_eq!((x.get(), y.get()), (30.0, 25.0));
    let layer = scene.hit_test(10.0, 10.0).unwrap().layer;
    assert_eq!(scene[layer].offset(), [-30.0, -25.0]);
    let clip = scene[layer].placement().clip_rect();
    assert_eq!(clip, Some(Rect::new(0.0, 0.0, 100.0, 45.0)));
    assert!(!scrolling::scroll_at(&scene, 10.0, 50.0, 50.0, 0.0));
}

#[test]
fn a_drag_keeps_its_axis_when_the_finger_changes_direction() {
    let mut scene = Scene::new();
    let (x, y) = (signal(0.0), signal(0.0));
    mount(&mut scene, nested(x, y), 100.0, 100.0, 1.0);
    assert!(!testing::drag_begin(&scene, 90.0, 60.0, 0.0));
    assert!(!testing::drag_move(89.0, 58.0, 0.01));
    assert!(testing::drag_move(70.0, 59.0, 0.02));
    assert!(testing::drag_move(50.0, 5.0, 0.04));
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    assert_eq!((x.get(), y.get()), (20.0, 0.0));
    assert!(testing::drag_end(0.05));
    assert!(testing::coast(0.01));
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    assert!(x.get() > 20.0);
    assert_eq!(y.get(), 0.0);
    assert!(testing::drag_begin(&scene, 90.0, 60.0, 1.0));
    assert!(!testing::coast(0.01));
    assert!(testing::drag_move(89.0, 40.0, 1.02));
    assert!(testing::drag_move(89.0, 20.0, 1.04));
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    assert_eq!(y.get(), 20.0);
}

#[test]
fn pulling_past_the_start_moves_the_layer_without_changing_the_position() {
    let mut scene = Scene::new();
    let position = signal(0.0);
    let root = crate::list(100, 25.0, |_| row().background(Rgba::BLACK))
        .position(position)
        .overscroll(true)
        .fill();
    mount(&mut scene, root, 100.0, 100.0, 1.0);
    let layer = scene.hit_test(5.0, 5.0).expect("first row").layer;
    scene[layer].quads.flush_rects(|_, _| {});
    scene[layer].quads.flush_styles(|_, _| {});
    assert!(!testing::drag_begin(&scene, 50.0, 20.0, 0.0));
    assert!(testing::drag_move(50.0, 40.0, 0.02));
    assert!(testing::drag_move(50.0, 80.0, 0.06));
    assert_eq!(flush::flush(&mut scene, 100.0, 100.0, 1.0), 0);
    let offset = scene[layer].offset()[1];
    assert!(offset > 0.0 && offset < 40.0);
    assert_eq!(position.get(), 0.0);
    assert!(scene.hit_test(5.0, 1.0).is_none());
    assert!(!scene[layer].quads.is_dirty());
    assert!(!testing::coast(0.01), "the finger still holds the list");

    assert!(
        testing::drag_end(0.3),
        "a stationary release also springs back"
    );
    for _ in 0..120 {
        if !testing::coast(1.0 / 120.0) {
            break;
        }
    }
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    assert_eq!(scene[layer].offset(), [0.0, 0.0]);
    assert_eq!(position.get(), 0.0);
    assert!(!scene[layer].quads.is_dirty());
}

#[test]
fn a_horizontal_fling_bounces_at_the_end_without_exporting_overscroll() {
    let mut scene = Scene::new();
    let position = signal(80.0);
    mount(
        &mut scene,
        strip(position).overscroll(true).fill(),
        100.0,
        80.0,
        1.0,
    );
    let layer = scene.hit_test(5.0, 5.0).expect("visible strip").layer;
    assert!(!testing::drag_begin(&scene, 90.0, 40.0, 0.0));
    assert!(testing::drag_move(70.0, 40.0, 0.02));
    assert!(testing::drag_move(60.0, 40.0, 0.03));
    assert!(testing::drag_end(0.04));
    let mut bounced = false;
    for _ in 0..240 {
        let moving = testing::coast(1.0 / 120.0);
        flush::flush(&mut scene, 100.0, 80.0, 1.0);
        let [x, y] = scene[layer].offset();
        bounced |= x < -160.0;
        assert_eq!(y, 0.0);
        assert!(position.get() <= 160.0);
        if !moving {
            break;
        }
    }
    assert!(bounced);
    assert_eq!(position.get(), 160.0);
    assert_eq!(scene[layer].offset(), [-160.0, 0.0]);
}

#[test]
fn a_programmatic_jump_cancels_the_edge_return() {
    let mut scene = Scene::new();
    let position = signal(0.0);
    mount(
        &mut scene,
        strip(position).overscroll(true).fill(),
        100.0,
        80.0,
        1.0,
    );
    let layer = scene.hit_test(5.0, 5.0).expect("visible strip").layer;
    testing::drag_begin(&scene, 15.0, 40.0, 0.0);
    assert!(testing::drag_move(35.0, 40.0, 0.02));
    assert!(testing::drag_move(85.0, 40.0, 0.06));
    assert!(testing::drag_end(0.3));
    flush::flush(&mut scene, 100.0, 80.0, 1.0);
    assert!(scene[layer].offset()[0] > 0.0);

    position.set(50.0);
    flush::flush(&mut scene, 100.0, 80.0, 1.0);
    assert!(!testing::coast(1.0 / 60.0));
    assert_eq!(scene[layer].offset(), [-50.0, 0.0]);
}

#[test]
fn an_indicator_moves_without_rewriting_its_quad_or_intercepting_taps() {
    let position = signal(0.0);
    let tapped = signal(false);
    let mut scene = Scene::new();
    let root = scroll()
        .fill()
        .scroll_indicator(Rgba::WHITE)
        .position(position)
        .child(
            row()
                .height(200.0)
                .background(Rgba::BLACK)
                .on_tap(move || tapped.set(true)),
        );
    mount(&mut scene, root, 100.0, 100.0, 1.0);
    let overlay = *scene.order().last().unwrap();
    assert!(!scene[overlay].hit_testable());
    assert_eq!(scene[overlay].offset(), [95.0, 2.0]);
    let node =
        gestures::handlers::tappable_at(&scene, 96.0, 6.0).expect("content beneath the indicator");
    gestures::handlers::tap(node);
    assert!(tapped.get());
    scene[overlay].quads.flush_rects(|_, _| {});
    scene[overlay].quads.flush_styles(|_, _| {});
    position.set(100.0);
    assert_eq!(flush::flush(&mut scene, 100.0, 100.0, 1.0), 0);
    assert_eq!(scene[overlay].offset(), [95.0, 50.0]);
    assert!(!scene[overlay].quads.is_dirty());
    flush::flush(&mut scene, 100.0, 300.0, 1.0);
    assert_eq!(scene[overlay].offset(), [0.0, 0.0]);
    scene[overlay]
        .quads
        .flush_rects(|_, rects| assert_eq!(rects, [Rect::default()]));
}

fn with_thumb(position: Signal<f64>, height: f32) -> (Scene, LayerId) {
    let mut scene = Scene::new();
    let content = row().height(height).shrink(0.0).background(Rgba::BLACK);
    let root = scroll()
        .fill()
        .scroll_indicator(Rgba::WHITE)
        .position(position)
        .child(content);
    mount(&mut scene, root, 100.0, 100.0, 1.0);
    let thumb = *scene.order().last().expect("the thumb's layer");
    (scene, thumb)
}

#[test]
fn a_thumb_fades_a_while_after_its_content_rests() {
    let position = signal(0.0);
    let (mut scene, thumb) = with_thumb(position, 1_000.0);
    assert_eq!(scene[thumb].opacity(), 1.0, "there is more to see");
    let stay = |after: Instant| testing::next_indicator_fade().expect("it will fade") - after;
    let first = stay(Instant::now()).as_millis();
    assert!((500..=1_200).contains(&first), "{first} ms at first");

    let moved = Instant::now();
    position.set(300.0);
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    let later = stay(moved).as_millis();
    assert!((300..1_000).contains(&later), "{later} ms from then on");
    testing::fade_thumbs_after(&mut scene, Duration::ZERO);
    assert!(scene[thumb].track().is_none(), "too soon");

    testing::fade_thumbs_after(&mut scene, Duration::from_millis(400));
    let track = scene[thumb].track().expect("on its way out");
    let shown: Vec<f32> = track.places().iter().map(|place| place.opacity).collect();
    assert_eq!(shown, [1.0, 0.0]);
    assert_eq!(
        testing::next_indicator_fade(),
        None,
        "nothing else to wake for"
    );

    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    assert!(scene[thumb].track().is_some(), "a flush lets it go on");
    position.set(310.0);
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    assert_eq!(
        (scene[thumb].opacity(), scene[thumb].track().is_none()),
        (1.0, true)
    );
}

#[test]
fn a_thumb_that_went_stays_away_while_its_screen_moves() {
    let across = signal(0.0);
    let mut scene = Scene::new();
    let content = row().height(1_000.0).shrink(0.0).background(Rgba::BLACK);
    let screen = scroll().fill().scroll_indicator(Rgba::WHITE).child(content);
    let screen = crate::column().fill().child(screen);
    let root = row()
        .fill()
        .child(screen.offset(move || [across.get(), 0.0]));
    mount(&mut scene, root, 100.0, 100.0, 1.0);
    let thumb = *scene.order().last().expect("the thumb's layer");
    testing::fade_thumbs_after(&mut scene, Duration::from_secs(2));

    across.set(40.0);
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    let place = scene[thumb].placement();
    assert_eq!((place.offset, place.opacity), ([135.0, 2.0], 0.0));
    assert!(scene[thumb].track().is_none());
}

#[test]
fn a_thumb_with_nothing_to_scroll_asks_for_nothing() {
    let (_scene, _) = with_thumb(signal(0.0), 60.0);
    assert_eq!(testing::next_indicator_fade(), None);
}

#[test]
fn rows_mounted_later_stay_below_the_thumb() {
    let count = signal(0_usize);
    let mut scene = Scene::new();
    let root = crate::list(
        move || count.get(),
        20.0,
        |_| row().background(Rgba::BLACK).opacity(0.5),
    )
    .fill()
    .scroll_indicator(Rgba::WHITE);
    mount(&mut scene, root, 100.0, 100.0, 1.0);
    let overlay = *scene.order().last().unwrap();
    count.set(100);
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    assert_eq!(scene.order().last(), Some(&overlay));
    assert_eq!(scene[overlay].offset(), [95.0, 2.0]);
    count.set(0);
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    assert_eq!(scene.order().last(), Some(&overlay));
    assert_eq!(scene[overlay].offset(), [0.0, 0.0]);
}

#[test]
fn an_unmounted_scroll_pane_releases_its_indicator_layer() {
    let open = signal(false);
    let mut scene = Scene::new();
    let root = crate::show(
        move || open.get(),
        || {
            strip(signal(0.0))
                .size(100.0, 80.0)
                .scroll_indicator(Rgba::WHITE)
        },
    );
    mount(&mut scene, root, 100.0, 80.0, 1.0);
    let initial = scene.order().len();
    for _ in 0..4 {
        open.set(true);
        flush::flush(&mut scene, 100.0, 80.0, 1.0);
        let thumb = *scene.order().last().unwrap();
        assert_eq!(scene[thumb].offset(), [2.0, 75.0]);
        open.set(false);
        flush::flush(&mut scene, 100.0, 80.0, 1.0);
        assert_eq!(scene.order().len(), initial);
        assert!(scene.order().iter().all(|id| scene[*id].hit_testable()));
    }
}

#[test]
fn a_position_from_before_the_content_was_mounted_is_kept() {
    let tall = || row().height(500.0).shrink(0.0).background(Rgba::BLACK);
    let mut scene = Scene::new();
    let (listed, shown) = (signal(90.0), signal(120.0));
    let rows = || vec![0, 1, 2];
    let page = crate::column()
        .fill()
        .child(
            scroll()
                .height(50.0)
                .position(listed)
                .each_value(rows, move |_| tall()),
        )
        .child(
            scroll()
                .height(50.0)
                .position(shown)
                .child(show(|| true, tall)),
        );

    mount(&mut scene, page, 100.0, 100.0, 1.0);

    assert_eq!((listed.get(), shown.get()), (90.0, 120.0));
}

fn pages() -> (crate::Headless, Signal<f64>) {
    let position = signal(0.0);
    let app = crate::Headless::new(400.0, 300.0, 1.0, move || {
        let page = |_| row().size(400.0, 300.0).shrink(0.0);
        let pages = horizontal_scroll().paged().position(position).fill();
        pages.children((0..5).map(page))
    });
    (app, position)
}

#[test]
fn a_paged_element_rests_a_box_at_a_time() {
    let (mut app, position) = pages();
    app.drag([300.0, 150.0], [180.0, 150.0], 2.0);
    app.settle();
    assert_eq!(position.get(), 0.0, "back from under half");
    app.drag([300.0, 150.0], [60.0, 150.0], 2.0);
    app.settle();
    assert_eq!(position.get(), 400.0, "on from past half");
}

#[test]
fn a_throw_goes_one_box_on_however_short_or_fast() {
    let (mut app, position) = pages();
    app.drag([300.0, 150.0], [260.0, 150.0], 0.05);
    app.settle();
    assert_eq!(position.get(), 400.0, "a short throw");
    app.drag([20.0, 150.0], [380.0, 150.0], 0.04);
    let mut least = f64::MAX;
    for _ in 0..60 {
        app.advance(0.016);
        least = least.min(position.get());
    }
    app.settle();
    assert_eq!(position.get(), 0.0, "back one box, not two");
    assert!(least >= 0.0, "never past it: {least}");
    app.drag([380.0, 150.0], [20.0, 150.0], 0.04);
    let mut most = 0.0_f64;
    for _ in 0..60 {
        app.advance(0.016);
        most = most.max(position.get());
    }
    app.settle();
    assert_eq!(position.get(), 400.0);
    assert!(most <= 400.0, "never past it: {most}");
}

#[test]
fn the_page_in_sight_stays_there_when_the_phone_turns() {
    let position = signal(800.0);
    let mut app = crate::Headless::new(400.0, 300.0, 1.0, move || {
        let page = |_| row().width_fraction(1.0).shrink(0.0);
        let pages = horizontal_scroll().paged().position(position).fill();
        pages.children((0..5).map(page))
    });
    app.settle();
    for (width, place) in [(700.0, 1_400.0), (400.0, 800.0)] {
        app.set_size(width, 300.0);
        app.settle();
        assert_eq!(position.get(), place, "the third of {width}");
    }
}

#[test]
fn content_that_does_not_grow_rests_at_a_page_when_the_phone_turns() {
    let (mut app, position) = pages();
    position.set(1_200.0);
    app.settle();
    app.set_size(800.0, 300.0);
    app.settle();
    assert_eq!(position.get(), 800.0, "the page with what was in sight");
}

struct Lists {
    scene: Scene,
    inner: Signal<f64>,
    outer: Signal<f64>,
}

impl Lists {
    fn new(shape: impl FnOnce(Element) -> Element) -> Self {
        let (inner, outer) = (signal(0.0), signal(0.0));
        let tall = |height| row().height(height).shrink(0.0).background(Rgba::BLACK);
        let list = scroll().position(inner).height(60.0).shrink(0.0);
        let page = scroll().position(outer).fill();
        let root = page
            .child(shape(list.child(tall(100.0))))
            .child(tall(400.0));
        let mut scene = Scene::new();
        mount(&mut scene, root, 100.0, 100.0, 1.0);
        Self {
            scene,
            inner,
            outer,
        }
    }

    fn drag(&mut self, from: f32, to: f32) -> (f64, f64) {
        testing::drag_begin(&self.scene, 50.0, from, 0.0);
        testing::drag_move(50.0, from + (to - from).signum() * 10.0, 0.1);
        testing::drag_move(50.0, to, 0.2);
        testing::drag_end(1.0);
        self.positions()
    }

    fn wheel(&mut self, by: f32) -> (f64, f64) {
        scrolling::scroll_at(&self.scene, 50.0, 5.0, 0.0, by);
        self.positions()
    }

    fn positions(&mut self) -> (f64, f64) {
        flush::flush(&mut self.scene, 100.0, 100.0, 1.0);
        (self.inner.get(), self.outer.get())
    }
}

#[test]
fn a_list_at_its_end_leaves_the_next_drag_to_the_one_around_it() {
    let mut lists = Lists::new(|list| list);
    assert_eq!(lists.drag(55.0, 5.0), (40.0, 0.0), "the list first");
    assert_eq!(lists.drag(55.0, 25.0), (40.0, 20.0), "then the page");
}

#[test]
fn a_wheel_goes_on_to_the_list_around_only_after_a_pause() {
    let start = Instant::now();
    let turn = |lists: &mut Lists, by: f32, after: u64| {
        clock::set_override(Some(start + Duration::from_millis(after)));
        lists.wheel(by)
    };
    let mut lists = Lists::new(|list| list);
    assert_eq!(turn(&mut lists, 30.0, 0), (30.0, 0.0));
    assert_eq!(turn(&mut lists, 30.0, 16), (40.0, 0.0), "to its end");
    assert_eq!(turn(&mut lists, 30.0, 32), (40.0, 0.0), "the same turn");
    assert_eq!(turn(&mut lists, 30.0, 400), (40.0, 30.0), "another one");
    clock::set_override(None);
}

#[test]
fn a_list_that_contains_its_drags_never_moves_the_one_around_it() {
    let mut lists = Lists::new(Element::contain_drags);
    assert_eq!(lists.drag(55.0, 5.0), (40.0, 0.0));
    assert_eq!(lists.drag(55.0, 25.0), (40.0, 0.0));
    assert_eq!(lists.wheel(30.0), (40.0, 0.0));
    let mut lists = Lists::new(|list| row().shrink(0.0).contain_drags().child(list.width(100.0)));
    assert_eq!(lists.drag(55.0, 5.0), (40.0, 0.0), "or one inside of it");
    assert_eq!(lists.drag(55.0, 25.0), (40.0, 0.0));
}

struct Locked {
    app: Headless,
    is_locked: Signal<bool>,
    inner: Signal<f64>,
    outer: Signal<f64>,
}

impl Locked {
    fn new(is_locked: bool) -> Self {
        let (is_locked, inner, outer) = (signal(is_locked), signal(0.0), signal(0.0));
        let app = Headless::new(200.0, 300.0, 1.0, move || {
            let tall = || row().size(200.0, 9_000.0).shrink(0.0);
            let list = scroll().height(250.0).shrink(0.0).child(tall());
            let list = list.position(inner).scroll_locked(is_locked);
            scroll().fill().position(outer).child(list).child(tall())
        });
        Self {
            app,
            is_locked,
            inner,
            outer,
        }
    }

    fn places(&self) -> (f64, f64) {
        (self.inner.get(), self.outer.get())
    }
}

#[test]
fn a_locked_element_leaves_its_drags_to_what_is_around_it() {
    let mut screen = Locked::new(true);
    screen.app.press([100.0, 150.0]);
    screen.app.move_finger([100.0, 90.0], 1.0);
    let (inner, outer) = screen.places();
    assert!(inner == 0.0 && outer > 40.0, "{outer}");
    screen.app.advance(0.2);
    screen.app.lift();

    screen.outer.set(0.0);
    screen.inner.set(70.0);
    screen.app.advance(0.1);
    assert_eq!(screen.places(), (70.0, 0.0), "the app still moves it");

    screen.is_locked.set(false);
    screen.app.press([100.0, 150.0]);
    screen.app.move_finger([100.0, 90.0], 1.0);
    let (inner, outer) = screen.places();
    assert!(inner > 110.0 && outer == 0.0, "{inner}");
}

#[test]
fn an_element_stops_when_it_is_locked() {
    let mut screen = Locked::new(false);
    screen.app.drag([100.0, 200.0], [100.0, 100.0], 0.05);
    screen.app.advance(0.05);
    screen.is_locked.set(true);
    screen.app.advance(0.0);
    let glided = screen.places();
    screen.app.advance(0.5);
    assert_eq!(screen.places(), glided, "it does not go on by itself");

    screen.is_locked.set(false);
    screen.app.press([100.0, 150.0]);
    screen.app.move_finger([100.0, 100.0], 0.5);
    assert!(screen.inner.get() > glided.0 + 30.0);
    screen.is_locked.set(true);
    let held = screen.places();
    screen.app.move_finger([100.0, 50.0], 0.5);
    screen.app.lift();
    screen.app.advance(0.5);
    assert_eq!(screen.places(), held, "nor with the finger that had it");
}
