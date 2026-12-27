//! Elements that are seen as much as another is opaque over them.

use aratu_scene::{Clip, Image, LayerId, Masking, Scene};

use super::arrange::masonry;
use super::{BLUE, GREEN, RED};
use crate::host::memory::nodes_in_use;
use crate::{
    Element, Gradient, Headless, ImageSource, Insets, Material, Node, Rect, Rgba, column,
    element_ref, image, list, row, scroll, show, signal, text, text_input,
};

const SIDE: f32 = 200.0;
const SHAPE: Rgba = Rgba::rgb(1, 2, 3);

fn open(content: impl FnOnce() -> Element) -> Headless {
    let mut app = Headless::new(SIDE, SIDE, 1.0, content);
    app.settle();
    app
}

fn square(side: f32, color: Rgba) -> Element {
    column().size(side, side).background(color)
}

fn shape() -> Element {
    column().fill().background(SHAPE)
}

struct Painted {
    layer: LayerId,
    masking: Masking,
    rect: Rect,
    clip: Option<Rect>,
    opacity: f32,
}

// The first box of a color, where it is in the window.
fn painted(scene: &Scene, color: Rgba) -> Painted {
    let mut layers = scene.order().iter();
    let found = layers.find_map(|layer| {
        let shown = &scene[*layer];
        let mut fills = shown.quads.styles().iter().map(|style| style.fill);
        let rect = shown.quads.rects()[fills.position(|fill| fill == color)?];
        let [x, y] = shown.offset();
        Some(Painted {
            layer: *layer,
            masking: scene.masking(*layer),
            rect: rect.at(rect.x + x, rect.y + y),
            clip: shown.clip().map(|Clip { rect, .. }| rect),
            opacity: shown.opacity(),
        })
    });
    found.expect("a box of the color")
}

fn is_masked(scene: &Scene, color: Rgba) -> bool {
    let within = painted(scene, color).masking.within;
    within.is_some_and(|part| !part.is_shape)
}

#[test]
fn an_element_is_seen_through_its_mask() {
    let app = open(|| {
        let masked = column().height(50.0).background(GREEN);
        let masked = masked.child(square(30.0, RED)).mask(shape());
        let page = column().fill().padding(10.0);
        page.child(square(20.0, BLUE)).child(masked)
    });
    let [outside, own, inside, over] = [BLUE, GREEN, RED, SHAPE].map(|it| painted(app.scene(), it));
    assert_eq!(outside.masking, Masking::default());
    let part = over.masking.within.expect("the shape of a mask");
    assert!(part.is_shape);
    for content in [own, inside] {
        let within = content.masking.within.expect("seen through it");
        assert_eq!((within.base, within.is_shape), (part.base, false));
        assert_eq!(content.clip, Some(Rect::new(10.0, 30.0, 180.0, 50.0)));
    }
    assert_eq!(over.rect, Rect::new(10.0, 30.0, 180.0, 50.0), "all of it");
    let base = app.scene()[part.base].clip().map(|clip| clip.rect);
    assert_eq!(base, Some(over.rect), "nothing past the box is seen");
}

#[test]
fn a_mask_keeps_its_size_in_a_column_and_changes_no_layout() {
    let masked = || {
        let words = column().child(square(30.0, RED));
        words.child(square(40.0, GREEN))
    };
    let app = open(move || {
        let masked = masked().mask(square(25.0, SHAPE));
        column().child(masked).child(square(10.0, BLUE))
    });
    let scene = app.scene();
    assert_eq!(painted(scene, SHAPE).rect, Rect::new(0.0, 0.0, 25.0, 25.0));
    assert_eq!(painted(scene, BLUE).rect, Rect::new(0.0, 70.0, 10.0, 10.0));
}

#[test]
fn a_mask_is_not_read_and_takes_no_touches() {
    let taps = signal(0);
    let mut app = open(move || {
        let button = row()
            .child(text("Go"))
            .on_tap(move || taps.update(|taps| *taps += 1));
        column().child(button).mask(shape().child(text("Shape")))
    });
    assert_eq!(app.read(), ["Go"]);
    app.tap("Go");
    assert_eq!(taps.get(), 1);
}

#[test]
fn a_finger_on_what_is_masked_does_not_scroll_the_mask() {
    let position = signal(0.0);
    let mut app = open(move || {
        let tall = || row().height(900.0).shrink(0.0).background(SHAPE);
        let card = column().height(100.0).shrink(0.0).background(RED);
        let card = card.mask(scroll().fill().child(tall()));
        scroll().fill().position(position).child(card).child(tall())
    });
    app.drag([50.0, 90.0], [50.0, 10.0], 0.3);
    app.settle();
    assert!(position.get() > 50.0, "{} of the page", position.get());
}

#[test]
fn the_inspector_finds_what_is_seen_and_not_its_mask() {
    let app = open(|| {
        let masked = column().height(50.0).padding(4.0).child(square(9.0, RED));
        column().child(masked.mask(shape().child(square(20.0, BLUE))))
    });
    assert!(app.scene().has_masks());
    for (x, depth) in [(6.0, 3), (15.0, 2)] {
        let path = crate::inspect(x, 8.0);
        assert_eq!(path.len(), depth, "from the root to there");
    }
}

#[test]
fn rules_of_the_app_do_not_get_to_know_of_a_mask() {
    let app = open(|| {
        let cards = [30.0, 20.0, 40.0].map(|side| square(side, Rgba::rgb(side as u8, 0, 0)));
        let wall = column().arrange(masonry(2)).children(cards);
        column().fill().child(wall.mask(shape()))
    });
    let scene = app.scene();
    let third = painted(scene, Rgba::rgb(40, 0, 0));
    assert_eq!(third.rect, Rect::new(100.0, 20.0, 100.0, 40.0));
    assert_eq!(painted(scene, SHAPE).rect, Rect::new(0.0, 0.0, SIDE, 60.0));
}

#[test]
fn what_scrolls_goes_under_a_mask_that_stays() {
    let mut app = open(|| {
        let rows = (0..20).map(|at| square(40.0, Rgba::rgb(at, 0, 9)));
        let list = scroll().children(rows).grow(1.0);
        column().fill().child(list).mask(shape())
    });
    app.drag([100.0, 150.0], [100.0, 50.0], 0.2);
    let scene = app.scene();
    assert!(painted(scene, Rgba::rgb(0, 0, 9)).rect.y < -50.0);
    assert!(is_masked(scene, Rgba::rgb(0, 0, 9)));
    assert_eq!(painted(scene, SHAPE).rect, Rect::new(0.0, 0.0, SIDE, SIDE));
}

#[test]
fn a_masked_scroll_view_with_little_in_it_has_nowhere_to_go() {
    let position = signal(0.0);
    let mut app = open(move || {
        let little = scroll().size(100.0, 100.0).child(square(30.0, RED));
        let bars = Insets::bottom(40.0);
        column().child(little.content_insets(bars).position(position).mask(shape()))
    });
    position.set(25.0);
    app.settle();
    assert_eq!(position.get(), 0.0);
}

#[test]
fn a_mask_takes_a_layer_and_what_is_seen_through_it_another() {
    let layers = |content: fn() -> Element| {
        let app = open(move || column().background(BLUE).child(content()));
        app.scene().order().len()
    };
    let plain = || square(60.0, RED).child(square(20.0, GREEN));
    let masked = || square(60.0, RED).mask(shape()).child(square(20.0, GREEN));
    assert_eq!([layers(plain), layers(masked)], [1, 3]);
}

#[test]
fn a_masked_element_moves_with_its_mask_and_fades_all_at_once() {
    let (down, opacity) = (signal(0.0), signal(1.0));
    let mut app = open(move || {
        let masked = square(60.0, RED).child(square(20.0, GREEN).opacity(0.5));
        let masked = masked.mask(shape()).opacity(opacity);
        let moved = column().child(masked.offset(move || [0.0, down.get()]));
        column().child(moved.opacity(0.5))
    });
    down.set(30.0);
    opacity.set(0.4);
    app.settle();
    let [own, inside, over] = [RED, GREEN, SHAPE].map(|it| painted(app.scene(), it));
    for it in [&own, &over] {
        assert_eq!(it.rect, Rect::new(0.0, 30.0, 60.0, 60.0));
        assert_eq!(it.clip, Some(it.rect));
    }
    assert_eq!([own.opacity, inside.opacity, over.opacity], [1.0, 0.5, 0.2]);

    opacity.set(0.0);
    app.settle();
    assert_eq!(app.scene().hit_test(10.0, 40.0), None, "all of it faded");
}

#[test]
fn a_mask_may_be_in_another() {
    let app = open(|| {
        let inner = square(50.0, RED).mask(shape().mask(square(9.0, BLUE)));
        column().child(inner).mask(square(80.0, GREEN))
    });
    let scene = app.scene();
    let next = |color: Rgba, times: usize| {
        let masking = scene.masking(painted(scene, color).layer);
        let mut around = None;
        for _ in 0..times {
            around = masking.next_inside(around, |base| scene.masking(base));
        }
        around.map(|part| part.is_shape)
    };
    assert_eq!([next(GREEN, 1), next(RED, 1)], [Some(true), Some(false)]);
    assert_eq!([next(RED, 2), next(RED, 3)], [Some(false), None]);
    assert_eq!([next(SHAPE, 1), next(SHAPE, 2)], [Some(false), Some(true)]);
    assert_eq!(next(SHAPE, 3), Some(false), "seen through its own");
    assert_eq!([next(BLUE, 3), next(BLUE, 4)], [Some(true), None]);
}

#[test]
fn what_comes_later_is_seen_through_the_mask_too() {
    let (is_shown, items) = (signal(false), signal(vec![1_u8]));
    let mut app = open(move || {
        let late = show(is_shown, || square(10.0, GREEN));
        let line = |item: u8| square(10.0, Rgba::rgb(item, 7, 7));
        let many = column().each_value(move || items.get(), line);
        let masked = column().mask(shape()).child(late).child(many);
        column().child(masked).child(square(5.0, BLUE))
    });
    is_shown.set(true);
    items.set(vec![1, 2]);
    app.settle();
    let scene = app.scene();
    for color in [GREEN, Rgba::rgb(1, 7, 7), Rgba::rgb(2, 7, 7)] {
        assert!(is_masked(scene, color), "{color:?}");
    }
    assert!(!is_masked(scene, BLUE));
    let order = scene
        .order()
        .iter()
        .map(|layer| scene.masking(*layer).within);
    let sides: Vec<bool> = order.map(|within| within.is_some()).collect();
    let changes = sides.windows(2).filter(|pair| pair[0] != pair[1]).count();
    assert_eq!(changes, 2, "its layers follow each other: {sides:?}");
}

#[test]
fn an_element_whose_children_come_from_a_list_keeps_its_mask() {
    let items = signal(vec![1_u8, 2, 3]);
    let many = move || {
        let line = |item: u8| square(10.0, Rgba::rgb(item, 7, 7));
        column().each_value(move || items.get(), line)
    };
    let page = element_ref();
    let mut app = open(move || {
        let page = column().fill().reference(page);
        page.child(many().mask(shape()))
    });
    let by_hand = Node::new(many().background(GREEN));
    page.node().expect("it is mounted").append(by_hand);
    app.settle();
    by_hand.set_mask(Node::new(column().fill().background(BLUE)));
    app.settle();
    items.set(vec![3, 1]);
    app.settle();
    assert_eq!(
        painted(app.scene(), SHAPE).rect,
        Rect::new(0.0, 0.0, SIDE, 20.0)
    );
    assert!(is_masked(app.scene(), Rgba::rgb(1, 7, 7)) && is_masked(app.scene(), GREEN));
    assert_eq!(
        painted(app.scene(), BLUE).rect,
        Rect::new(0.0, 20.0, SIDE, 20.0)
    );
}

#[test]
fn the_last_mask_given_to_an_element_is_the_one_it_has() {
    let app = open(|| {
        let masked = square(30.0, RED).mask(square(9.0, BLUE));
        let other = square(20.0, GREEN)
            .mask(square(8.0, BLUE))
            .child(square(3.0, RED));
        let page = column().child(masked.mask(shape()));
        page.child(other.mask(shape()))
    });
    let scene = app.scene();
    assert!(is_masked(scene, RED) && is_masked(scene, GREEN));
    let styles = scene
        .order()
        .iter()
        .flat_map(|layer| scene[*layer].quads.styles());
    let mut fills = styles.map(|style| style.fill);
    assert!(fills.all(|fill| fill != BLUE), "the first ones are gone");
    assert_eq!(nodes_in_use(), 8, "and not only hidden");
}

#[test]
fn a_mask_leaves_with_its_element() {
    let is_shown = signal(true);
    let mut app = open(move || {
        let masked = || square(30.0, RED).mask(shape());
        column()
            .child(show(is_shown, masked))
            .child(square(5.0, BLUE))
    });
    assert!(app.scene().has_masks());
    is_shown.set(false);
    app.settle();
    assert!(!app.scene().has_masks());
    is_shown.set(true);
    app.settle();
    assert!(is_masked(app.scene(), RED));
}

#[test]
fn a_node_gets_another_mask_by_hand_and_none() {
    let page = element_ref();
    let mut app = open(move || column().fill().reference(page));
    let [masked, content] = [column().size(90.0, 90.0), square(30.0, RED)].map(Node::new);
    masked.append(content);
    let [first, second] = [SHAPE, GREEN].map(|it| Node::new(square(20.0, it)));
    masked.set_mask(first);
    page.node().expect("it is mounted").append(masked);
    app.settle();
    assert!(is_masked(app.scene(), RED));
    assert!(painted(app.scene(), SHAPE).masking.within.is_some());
    let layers = app.scene().order().to_vec();
    masked.set_mask(first);
    app.settle();
    assert_eq!(app.scene().order(), layers, "it has that one already");

    masked.set_mask(second);
    app.settle();
    assert!(is_masked(app.scene(), RED) && first.is_alive());
    let part = painted(app.scene(), GREEN).masking.within;
    assert!(part.is_some_and(|part| part.is_shape));

    masked.set_mask(None);
    app.settle();
    assert!(!app.scene().has_masks() && second.is_alive());
    masked.append(second);
    app.settle();
    let there = painted(app.scene(), GREEN);
    assert_eq!(there.rect, Rect::new(0.0, 30.0, 20.0, 20.0), "as any child");
}

#[test]
fn an_element_whose_mask_left_by_hand_is_whole_again() {
    let page = element_ref();
    let mut app = open(move || column().fill().reference(page));
    let page = page.node().expect("it is mounted");
    let masked = Node::new(square(90.0, RED));
    page.append(masked);
    let leave: [fn(Node, Node); 3] = [
        |mask, _| mask.remove(),
        |mask, page| page.append(mask),
        |mask, page| page.append(Node::new(row().node(mask))),
    ];
    for leave in leave {
        let mask = Node::new(shape());
        masked.set_mask(mask);
        app.settle();
        assert!(is_masked(app.scene(), RED));
        leave(mask, page);
        app.settle();
        assert!(!app.scene().has_masks());
        mask.remove();
    }
}

#[test]
fn a_mask_goes_from_one_element_to_another_before_any_is_there() {
    let app = open(|| {
        let [first, second] = [RED, GREEN].map(|color| Node::new(square(30.0, color)));
        let mask = Node::new(shape());
        first.set_mask(mask);
        second.set_mask(mask);
        column().node(first).node(second)
    });
    let masked = [RED, GREEN].map(|color| is_masked(app.scene(), color));
    assert_eq!(masked, [false, true]);
}

#[test]
fn what_has_children_of_its_own_gets_a_mask_by_hand() {
    let page = element_ref();
    let mut app = open(move || column().fill().reference(page));
    let page = page.node().expect("it is mounted");
    let rows = || list(20, 10.0, |_| square(10.0, RED)).size(50.0, 40.0);
    let shown = || show(|| true, || square(30.0, RED));
    let each = || column().each_value(|| vec![30_u8], |side| square(side.into(), RED));
    let describe: [fn() -> Element; 3] = [rows, shown, each];
    for describe in describe {
        for is_there in [false, true] {
            let masked = Node::new(describe());
            if is_there {
                page.append(masked);
                app.settle();
            }
            masked.set_mask(Node::new(shape()));
            page.append(masked);
            app.settle();
            assert!(is_masked(app.scene(), RED));
            assert_eq!(
                painted(app.scene(), SHAPE).rect,
                masked.frame().expect("it is there")
            );
            masked.set_mask(None);
            app.settle();
            assert!(!is_masked(app.scene(), RED));
            masked.remove();
        }
    }
}

#[test]
fn what_floats_in_a_mask_stays_in_it_when_its_element_is_painted_elsewhere() {
    let page = element_ref();
    let mut app = open(move || column().fill().reference(page));
    let shown = || show(|| true, || square(90.0, RED));
    let masked = Node::new(shown());
    let spot = square(9.0, SHAPE).absolute().left(5.0);
    masked.set_mask(Node::new(column().fill().child(spot)));
    page.node().expect("it is mounted").append(masked);
    app.settle();
    masked.describe(shown().material(Material::GLASS));
    app.settle();
    let part = painted(app.scene(), SHAPE).masking.within;
    assert!(part.is_some_and(|part| part.is_shape));
}

#[test]
fn an_element_that_gets_a_mask_stays_under_what_covers_it() {
    let page = element_ref();
    let mut app = open(move || column().fill().reference(page));
    let page = page.node().expect("it is mounted");
    let [under, over] = [RED, BLUE].map(|color| Node::new(square(60.0, color).absolute()));
    let inside = Node::new(square(30.0, GREEN));
    under.append(inside);
    page.append(under);
    page.append(over);
    app.settle();
    inside.set_mask(Node::new(shape()));
    app.settle();
    let scene = app.scene();
    let place = |color: Rgba| {
        let layer = painted(scene, color).layer;
        scene.order().iter().position(|other| *other == layer)
    };
    assert!(is_masked(scene, GREEN));
    assert!(place(RED) < place(GREEN) && place(GREEN) < place(BLUE));
}

#[test]
fn an_element_described_again_keeps_the_mask_put_by_hand() {
    let page = element_ref();
    let mut app = open(move || column().fill().reference(page));
    let masked = Node::new(square(90.0, RED));
    masked.set_mask(Node::new(shape()));
    masked.describe(square(80.0, RED));
    page.node().expect("it is mounted").append(masked);
    app.settle();
    assert!(is_masked(app.scene(), RED));
    masked.describe(scroll().size(70.0, 70.0).background(GREEN));
    app.settle();
    assert!(is_masked(app.scene(), GREEN));
    assert_eq!(
        painted(app.scene(), SHAPE).rect,
        Rect::new(0.0, 0.0, 70.0, 70.0)
    );
}

#[test]
fn what_comes_to_the_mask_of_an_image_is_a_part_of_its_shape() {
    let page = element_ref();
    let mut app = open(move || column().fill().reference(page));
    let [masked, mask] = [square(90.0, RED), shape()].map(Node::new);
    masked.set_mask(mask);
    page.node().expect("it is mounted").append(masked);
    app.settle();
    let pixels = Image::new(2, 2, vec![200; 16]).expect("a valid size");
    masked.describe(image(ImageSource::Pixels(pixels)).size(60.0, 50.0));
    app.settle();
    mask.append(Node::new(square(9.0, BLUE)));
    app.settle();
    for color in [SHAPE, BLUE] {
        let part = painted(app.scene(), color).masking.within;
        assert!(part.is_some_and(|part| part.is_shape), "{color:?}");
    }
}

#[test]
#[should_panic(expected = "keeps its children and its mask")]
fn an_element_is_not_described_again_with_another_mask() {
    open(|| {
        let node = Node::new(square(30.0, RED));
        node.describe(square(30.0, RED).mask(shape()));
        column().node(node)
    });
}

#[test]
#[should_panic(expected = "a text has no mask of its own")]
fn a_text_has_no_mask_of_its_own() {
    open(|| column().child(text("Words").mask(shape())));
}

#[test]
#[should_panic(expected = "a text has no mask of its own")]
fn a_field_gets_no_mask_by_hand() {
    open(|| {
        let field = Node::new(text_input(signal("Words".into())));
        field.set_mask(Node::new(shape()));
        column().node(field)
    });
}

#[test]
fn a_mask_of_a_gradient_fades_the_ends_of_a_list() {
    let fading = Gradient::new([Rgba::BLACK, Rgba::TRANSPARENT]).angle(0.0);
    let app = open(move || {
        let ends = column().fill().child(column().grow(1.0).background(SHAPE));
        let ends = ends.child(column().height(30.0).gradient(fading));
        column().fill().child(square(200.0, RED)).mask(ends)
    });
    let scene = app.scene();
    assert_eq!(
        painted(scene, SHAPE).rect,
        Rect::new(0.0, 0.0, 200.0, 170.0)
    );
}
