//! What is relative is painted over the nodes before it that may cover it.

use super::super::{GREEN, RED, quad_at};
use super::{card, screen};
use crate::{
    Element, Headless, Insets, Node, Rgba, Template, column, element_ref, row, signal, text,
};

fn cover() -> Element {
    column().absolute().inset(0.0).background(GREEN)
}

fn relative_card() -> Element {
    column().height(40.0).background(RED).relative()
}

fn on_top(app: &mut Headless) -> Rgba {
    app.settle();
    quad_at(app.scene(), 50.0, 20.0).1.fill
}

#[test]
fn what_is_relative_is_over_the_absolute_nodes_before_it() {
    for comes_late in [false, true] {
        let (mut app, all) = screen();
        let (card, cover) = (Node::new(relative_card()), Node::new(cover()));
        all.append(card);
        if comes_late {
            app.settle();
        }
        all.insert_before(cover, card);
        assert_eq!(on_top(&mut app), RED);
        all.append(cover);
        assert_eq!(on_top(&mut app), GREEN);
        all.insert_before(cover, card);
        assert_eq!(on_top(&mut app), RED);
        all.append(super::card(10.0));
        cover.remove();
        assert_eq!(on_top(&mut app), RED);
    }
}

#[test]
fn only_what_is_relative_is() {
    let (mut app, all) = screen();
    let card = card(40.0);
    all.append(Node::new(cover()));
    all.append(card);
    assert_eq!(on_top(&mut app), GREEN);
    card.set_layout(Element::relative);
    assert_eq!(on_top(&mut app), RED);
    card.describe(column().height(40.0).background(RED));
    assert_eq!(on_top(&mut app), GREEN);
}

#[test]
fn a_node_is_under_the_next_ones_once_it_may_cover_them() {
    let (mut app, all) = screen();
    let in_flow = || row().height(40.0).background(GREEN);
    let below = Node::new(in_flow());
    all.append(below);
    all.append(Node::new(relative_card()));
    assert_eq!(on_top(&mut app), GREEN);
    below.describe(cover());
    assert_eq!(on_top(&mut app), RED);
    below.describe(in_flow());
    assert_eq!(on_top(&mut app), GREEN, "side by side again");
    below.set_layout(|element| element.absolute().inset(0.0));
    assert_eq!(on_top(&mut app), RED);
}

#[test]
fn a_node_pulled_over_another_is_under_the_next_relative_one() {
    let (mut app, all) = screen();
    all.append(card(10.0));
    let pulled = |color, top| {
        let insets = Insets {
            top,
            ..Insets::default()
        };
        let element = row().height(80.0).background(color).relative();
        Node::new(element.margin_edges(insets))
    };
    all.append(pulled(GREEN, -10.0));
    all.append(pulled(RED, -80.0));
    assert_eq!(on_top(&mut app), RED);
    all.append(pulled(GREEN, -80.0));
    assert_eq!(on_top(&mut app), GREEN);
}

#[test]
fn a_node_covers_the_one_before_it_once_what_it_follows_pulls_it_over() {
    let (top, (mut app, all)) = (signal(0.0), screen());
    let words = || row().height(40.0).child(text("MMMMMMMM").font_size(30.0));
    let pulled = row().height(40.0).background(GREEN);
    all.append(Node::new(words()));
    all.append(Node::new(
        pulled.margin_edges(move || Insets::top(top.get())),
    ));
    all.append(Node::new(relative_card().margin_edges(Insets::top(-40.0))));
    app.settle();
    top.set(-40.0);
    assert_eq!(on_top(&mut app), RED);
    let scene = app.scene();
    let layers = || scene.order().iter().map(|id| &scene[*id]);
    let text = layers().position(|layer| !layer.glyphs.is_empty());
    let cover = layers().position(|layer| layer.quads.styles().iter().any(|it| it.fill == GREEN));
    assert!(cover > text, "{cover:?} {text:?}");
}

#[test]
fn a_node_put_before_what_was_described_with_its_parent_is_under_it() {
    let ((mut app, all), described) = (screen(), element_ref());
    let parent = Node::new(column().child(relative_card().reference(described)));
    all.append(parent);
    assert_eq!(on_top(&mut app), RED);
    let cover = Node::new(cover().height(400.0));
    parent.insert_before(cover, described.node().expect("it is mounted"));
    assert_eq!(on_top(&mut app), RED);
    parent.append(cover);
    assert_eq!(on_top(&mut app), GREEN);
}

#[test]
fn the_copies_of_a_template_are_painted_in_order_too() {
    let (mut app, all) = screen();
    let words = relative_card().child(text("words"));
    let content = column().child(cover()).child(words);
    let template = Template::new(content);
    let copies: Vec<_> = (0..3).map(|_| template.copy()).collect();
    for copy in &copies {
        all.append(*copy);
    }
    assert_eq!(on_top(&mut app), RED);
    assert_eq!(app.read(), ["words"; 3]);
    copies[0].nth(1).describe(cover().height(400.0));
    assert_eq!(on_top(&mut app), RED);
}

#[test]
fn the_shape_of_a_mask_covers_nothing() {
    let layers = |card: fn() -> Element| {
        let (mut app, all) = screen();
        let masked = Node::new(column().height(80.0));
        all.append(masked);
        masked.set_mask(Node::new(cover()));
        masked.append(Node::new(card()));
        app.settle();
        masked.append(Node::new(card()));
        app.settle();
        app.scene().order().len()
    };
    let in_flow = || column().height(40.0).background(RED);
    assert_eq!(layers(relative_card), layers(in_flow));
}
