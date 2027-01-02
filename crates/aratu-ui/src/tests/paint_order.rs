mod piles;
mod pulled;

use std::time::{Duration, Instant};

use aratu_scene::{Image, Scene};

use crate::host::{access, flush};
use crate::{
    Element, Fit, Insets, Rgba, Shadow, Signal, column, image, mount, row, scroll, show, signal,
    text,
};

const RED: Rgba = Rgba::rgb(255, 0, 0);
const BLUE: Rgba = Rgba::rgb(0, 0, 255);
const INK: Rgba = Rgba::BLACK;
const SIDE: f32 = 200.0;

#[derive(Debug, PartialEq)]
enum Painted {
    Nothing,
    Box(Rgba),
    Picture(Rgba),
    Letter(Rgba),
}

fn painted_at(scene: &Scene, x: f32, y: f32) -> Painted {
    for layer in scene.order().iter().rev() {
        let layer = &scene[*layer];
        let [dx, dy] = layer.offset();
        let (x, y) = (x - dx, y - dy);
        if let Some(letter) = layer.glyphs.hit_test(x, y) {
            return Painted::Letter(layer.glyphs.style(letter).expect("a letter").color);
        }
        if let Some(picture) = layer.pictures.hit_test(x, y) {
            let style = layer.pictures.style(picture).expect("a picture");
            let (_, image) = scene.images.slot(style.image()).expect("its image");
            let texel = std::array::from_fn(|at| image.pixels()[at]);
            return Painted::Picture(Rgba(texel));
        }
        let boxes = layer.quads.rects().iter().zip(layer.quads.styles());
        let mut shown = boxes.filter(|(rect, style)| rect.contains(x, y) && style.fill.0[3] > 0);
        if let Some((_, style)) = shown.next_back() {
            return Painted::Box(style.fill);
        }
    }
    Painted::Nothing
}

fn mounted(root: Element) -> Scene {
    let mut scene = Scene::new();
    mount(&mut scene, column().fill().child(root), SIDE, SIDE, 1.0);
    scene
}

fn letters(color: Rgba) -> Element {
    text("MMMMMMMM").font_size(40.0).color(color)
}

fn photo() -> Element {
    let pixels = Image::new(1, 1, vec![255; 4]).expect("one texel");
    image(pixels).fit(Fit::Fill)
}

fn over(color: Rgba) -> Element {
    row().absolute().inset(0.0).background(color)
}

fn note() -> Element {
    row()
        .absolute()
        .left(0.0)
        .size(100.0, 50.0)
        .background(BLUE)
}

#[test]
fn an_absolute_box_covers_the_text_of_an_absolute_one_before_it() {
    let card = row().size(100.0, 50.0);
    let scene = mounted(card.child(over(RED).child(letters(INK))).child(over(BLUE)));
    assert_eq!(painted_at(&scene, 20.0, 25.0), Painted::Box(BLUE));
}

#[test]
fn an_absolute_box_covers_an_absolute_picture_before_it() {
    let card = row().size(100.0, 50.0);
    let photo = photo().absolute().inset(0.0);
    let scene = mounted(card.child(photo).child(over(BLUE)));
    assert_eq!(painted_at(&scene, 20.0, 25.0), Painted::Box(BLUE));
}

#[test]
fn what_is_inside_a_picture_is_painted_over_it() {
    let photo = photo().size(100.0, 50.0);
    let scene = mounted(photo.child(row().size(40.0, 40.0).background(BLUE)));
    assert_eq!(painted_at(&scene, 20.0, 25.0), Painted::Box(BLUE));
}

#[test]
fn what_is_inside_a_picture_stays_over_it_as_a_margin_pulls_it_and_lets_it_go() {
    let top = signal(0.0);
    let badge = row().size(40.0, 40.0).background(BLUE);
    let photo = photo().size(100.0, 50.0).child(badge);
    let photo = photo.margin_edges(move || Insets::top(top.get()));
    let words = text("MM").font_size(40.0).color(INK);
    let words = row().size(100.0, 50.0).child(words);
    let mut scene = mounted(column().child(words).child(photo));
    for (pulled, y) in [(-50.0, 25.0), (0.0, 75.0), (-50.0, 25.0), (0.0, 75.0)] {
        top.set(pulled);
        flush::flush(&mut scene, SIDE, SIDE, 1.0);
        assert_eq!(painted_at(&scene, 20.0, y), Painted::Box(BLUE));
        assert_eq!(
            painted_at(&scene, 60.0, y),
            Painted::Picture(Rgba([255; 4]))
        );
    }
}

fn pull(scene: &mut Scene, side: Signal<f32>, by: f32) {
    side.set(by);
    flush::flush(scene, SIDE, SIDE, 1.0);
}

#[test]
fn a_menu_of_a_bar_that_hid_by_its_margin_covers_what_it_did_before() {
    let hidden = signal(0.0);
    let badge = row().absolute().top(0.0).size(40.0, 40.0).background(RED);
    let menu = row().absolute().top(-50.0).size(60.0, 50.0);
    let bar = row().size(100.0, 40.0).child(menu.background(BLUE));
    let bar = bar.margin_edges(move || Insets::bottom(hidden.get()));
    let card = row().size(100.0, 50.0).child(badge);
    let mut scene = mounted(column().child(card).child(bar));
    for margin in [-40.0, 0.0, -40.0, 0.0] {
        pull(&mut scene, hidden, margin);
        assert_eq!(painted_at(&scene, 20.0, 20.0), Painted::Box(BLUE));
    }
}

#[test]
fn a_picture_that_was_pulled_is_under_what_slides_over_it_again() {
    let top = signal(0.0);
    let photo = photo().size(100.0, 50.0).offset([0.0, 30.0]);
    let photo = photo.margin_edges(move || Insets::top(top.get()));
    let page = row().size(100.0, 50.0).background(BLUE);
    let mut scene = mounted(column().child(photo).child(page));
    for _ in 0..3 {
        pull(&mut scene, top, -40.0);
        pull(&mut scene, top, 0.0);
        assert_eq!(painted_at(&scene, 20.0, 60.0), Painted::Box(BLUE));
    }
}

#[test]
fn what_is_let_go_after_the_one_next_to_it_is_under_that_one_again() {
    let tops = [signal(0.0), signal(0.0)];
    let card = |color: Rgba, top: Signal<f32>| {
        let card = row().size(100.0, 50.0).background(color);
        card.margin_edges(move || Insets::top(top.get()))
    };
    let first = card(RED, tops[0]).offset([0.0, 30.0]);
    let mut scene = mounted(column().child(first).child(card(BLUE, tops[1])));
    for (side, by) in [(0, -10.0), (1, -10.0), (1, 0.0), (0, 0.0)] {
        pull(&mut scene, tops[side], by);
    }
    assert_eq!(painted_at(&scene, 20.0, 60.0), Painted::Box(BLUE));
}

#[test]
fn what_a_show_shows_covers_the_one_before_it_if_that_is_pulled_later() {
    let bottom = signal(0.0);
    let pulled = row().size(100.0, 50.0).background(RED);
    let pulled = pulled.margin_edges(move || Insets::bottom(bottom.get()));
    let card = || row().size(100.0, 50.0).background(BLUE).relative();
    let mut scene = mounted(column().child(pulled).child(show(|| true, card)));
    for margin in [-30.0, 0.0, -30.0] {
        pull(&mut scene, bottom, margin);
        let painted = if margin < 0.0 { BLUE } else { RED };
        assert_eq!(painted_at(&scene, 20.0, 35.0), Painted::Box(painted));
    }
}

#[test]
fn all_that_margins_pull_shares_a_layer_as_with_plain_ones() {
    let layers = |pull: fn(Element) -> Element| {
        let card = |_| {
            let words = row().size(60.0, 40.0).child(letters(INK));
            let cover = row().size(40.0, 40.0).background(BLUE);
            row().child(words).child(pull(cover))
        };
        mounted(column().children((0..20).map(card))).order().len()
    };
    let plain = layers(|cover| cover.margin_edges(Insets::left(-20.0)));
    let followed = layers(|cover| cover.margin_edges(|| Insets::left(-20.0)));
    assert_eq!(followed, plain);
}

#[test]
fn what_slides_over_an_element_covers_it_if_its_margin_follows_a_closure() {
    let bar = row().size(100.0, 50.0).background(RED).margin(|| 0.0);
    let panel = row().size(100.0, 50.0).background(BLUE);
    let scene = mounted(column().child(bar).child(panel.offset(|| [0.0, -50.0])));
    assert_eq!(painted_at(&scene, 20.0, 25.0), Painted::Box(BLUE));
}

#[test]
fn a_pile_has_as_many_layers_as_levels_whatever_the_number_of_elements() {
    let caption = || over(BLUE).child(text("M").font_size(40.0));
    let card = |_| {
        let card = row().size(100.0, 50.0);
        card.child(photo().absolute().inset(0.0)).child(caption())
    };
    let scene = mounted(column().children((0..100).map(card)));
    assert_eq!(
        scene.order().len(),
        3,
        "the flow, the photos and the captions"
    );

    let badge = || row().size(10.0, 10.0).background(RED);
    let photos = (0..100).map(|_| photo().size(100.0, 50.0).child(badge()));
    let scene = mounted(column().children(photos));
    assert_eq!(scene.order().len(), 2, "the photos and the badges");
}

#[test]
fn what_comes_after_something_faded_goes_to_the_layer_under_it() {
    let button = || row().size(10.0, 10.0).background(RED).opacity(0.5);
    let line = |_| {
        row()
            .child(letters(INK))
            .child(button())
            .child(letters(INK))
    };
    let scene = mounted(column().children((0..100).map(line)));
    assert_eq!(scene.order().len(), 101, "the flow and the buttons");

    let shadow = Shadow {
        color: INK,
        offset: [0.0, -5.0],
        blur: 0.0,
        spread: 0.0,
    };
    let bar = row().size(100.0, 10.0).background(BLUE).shadow(shadow);
    let faded = row().size(100.0, 50.0).background(RED).opacity(0.5);
    let scene = mounted(column().child(faded).child(bar));
    assert_eq!(painted_at(&scene, 20.0, 47.0), Painted::Box(INK), "over it");
}

#[test]
fn an_element_shifted_over_the_one_before_it_covers_its_text() {
    let avatars = row()
        .child(row().size(50.0, 50.0).background(RED).child(letters(INK)))
        .child(row().size(50.0, 50.0).background(BLUE).left(-40.0));
    let scene = mounted(avatars);
    assert_eq!(painted_at(&scene, 20.0, 25.0), Painted::Box(BLUE));
}

#[test]
fn what_moves_in_an_absolute_element_covers_the_ones_before_it() {
    let away = row().absolute().left(0.0).top(100.0).size(50.0, 50.0);
    let faded = away.opacity(0.9).child(over(RED).offset([0.0, -100.0]));
    let pile = row()
        .size(100.0, 50.0)
        .child(over(BLUE).child(letters(INK)));
    let scene = mounted(pile.child(note()).child(faded));
    assert_eq!(painted_at(&scene, 20.0, 25.0), Painted::Box(RED));
}

#[test]
fn an_absolute_box_that_comes_later_still_covers_the_ones_before_it() {
    let shown = signal(false);
    let card = row().size(100.0, 50.0);
    let covered = over(RED).child(letters(INK));
    let root = card.child(covered).child(show(move || shown.get(), note));
    let mut scene = mounted(root);
    assert_eq!(painted_at(&scene, 20.0, 25.0), Painted::Letter(INK));
    for _ in 0..3 {
        shown.set(true);
        flush::flush(&mut scene, SIDE, SIDE, 1.0);
        assert_eq!(painted_at(&scene, 20.0, 25.0), Painted::Box(BLUE));
        shown.set(false);
        flush::flush(&mut scene, SIDE, SIDE, 1.0);
        assert_eq!(painted_at(&scene, 20.0, 25.0), Painted::Letter(INK));
    }
}

#[test]
fn a_header_before_a_screen_covers_all_of_it_and_is_read_first() {
    let header = row().absolute().left(0.0).top(0.0).right(0.0).height(50.0);
    let header = header.background(BLUE).child(text("Title"));
    let moved = row().height(60.0).background(RED).offset([0.0, 1.0]);
    let page = scroll().height(60.0).child(letters(INK)).child(over(RED));
    let screen = column().fill().clip().child(moved).child(page);
    let screen = screen.child(over(RED).child(text("Words")));
    let scene = mounted(column().fill().child(header).child(screen));
    assert_eq!(painted_at(&scene, 150.0, 25.0), Painted::Box(BLUE));
    assert_eq!(painted_at(&scene, 150.0, 70.0), Painted::Box(RED));
    let read = access::elements().into_iter().map(|read| read.label);
    let read: Vec<_> = read.filter(|label| !label.is_empty()).collect();
    assert_eq!(read, ["Title", "MMMMMMMM", "Words"]);
}

#[test]
fn an_absolute_box_that_comes_later_stays_under_the_ones_after_it() {
    let shown = signal(false);
    let card = row().size(100.0, 50.0);
    let root = card.child(show(move || shown.get(), note)).child(over(RED));
    let mut scene = mounted(root);
    shown.set(true);
    flush::flush(&mut scene, SIDE, SIDE, 1.0);
    assert_eq!(painted_at(&scene, 20.0, 25.0), Painted::Box(RED));
}

#[test]
#[ignore = "prints timings: cargo test --release -p aratu-ui time_a_thousand_cards -- --ignored --nocapture"]
fn time_a_thousand_cards() {
    type Build = fn() -> Element;
    fn card() -> Element {
        row().size(300.0, 40.0).shrink(0.0).background(RED)
    }
    fn words() -> Element {
        column().child(text("A card of a long page").font_size(14.0))
    }
    let kinds: [(&str, Build); 5] = [
        ("words", || card().child(words())),
        ("words and a badge", || {
            let badge = row().absolute().inset(2.0).width(8.0).background(BLUE);
            card().child(words()).child(badge)
        }),
        ("words over a cover", || {
            card().child(over(BLUE)).child(words().relative())
        }),
        ("words pulled by what they follow", || {
            card().child(words().margin_edges(|| Insets::left(-4.0)))
        }),
        ("absolute words over a cover", || {
            card().child(over(BLUE)).child(words().absolute())
        }),
    ];
    for (name, card) in kinds {
        let mut layers = 0;
        let mut times: Vec<[Duration; 2]> = (0..31)
            .map(|_| {
                let (mut scene, top) = (Scene::new(), signal(0.0));
                let page = move || column().padding(top).children((0..1_000).map(|_| card()));
                let start = Instant::now();
                mount(&mut scene, page(), SIDE, SIDE, 1.0);
                let mounted = start.elapsed();
                top.set(5.0);
                let start = Instant::now();
                flush::flush(&mut scene, SIDE, SIDE, 1.0);
                layers = scene.order().len();
                [mounted, start.elapsed()]
            })
            .collect();
        times.sort_unstable();
        let [mounted, moved] = times[15];
        println!("{name}: mounted in {mounted:?}, moved in {moved:?}, {layers} layers");
    }
}
