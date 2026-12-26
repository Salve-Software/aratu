//! What goes into a scroll element, or comes out of one, with layers of its own.

use aratu_scene::Scene;

use super::{VIEW, flush};
use crate::{Node, column, element_ref, mount, row, scroll, signal, text};

fn letters(scene: &mut Scene) -> usize {
    flush(scene);
    let glyphs = scene.order().iter().map(|id| &scene[*id].glyphs);
    let rects = glyphs.flat_map(|glyphs| glyphs.rects());
    rects.filter(|rect| rect.w > 0.0).count()
}

#[test]
fn what_is_faded_has_letters_only_near_sight_once_it_is_in_what_scrolls() {
    let (page, position) = (element_ref(), signal(0.0));
    let list = Node::new(scroll().height(200.0).position(position));
    list.append(Node::new(row().height(3_000.0)));
    let mut scene = Scene::new();
    let root = column().reference(page).node(list);
    mount(&mut scene, root, VIEW.0, VIEW.1, 1.0);
    let page = page.node().expect("it is mounted");

    let inner = Node::new(column().child(text("inner")));
    let faded = Node::new(column().child(text("outer")));
    faded.append(inner);
    faded.set_opacity(0.5);
    inner.set_opacity(0.5);
    page.append(faded);
    assert_eq!(letters(&mut scene), 10);
    list.append(faded);
    assert_eq!(letters(&mut scene), 0);
    position.set(3_000.0);
    assert_eq!(letters(&mut scene), 10);
    position.set(0.0);
    assert_eq!(letters(&mut scene), 0);
    page.append(faded);
    assert_eq!(letters(&mut scene), 10);
}
