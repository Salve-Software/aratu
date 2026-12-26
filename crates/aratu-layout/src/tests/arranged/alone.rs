//! The size of a child as it says, against the one that it has by itself in a column.

use std::rc::Rc;

use crate::grid::Grid;
use crate::tests::plans::{Grower, format_plan, shrink};
use crate::tests::{LiveTree, Plan, seeds};
use crate::{Align, Arrange, Axis, Children, Extent, Length, Room, Side, Size, Style, Tree};

const WINDOW: [f32; 2] = [300.0, 400.0];
const KNOWN: [&str; 7] = [
    "align", "justify", "parts", "limits", "ratio", "wrap", "reversed",
];

struct Alone;

impl Arrange for Alone {
    fn size(&self, _: Room, _: &mut Children<'_>) -> Size {
        WINDOW.into()
    }

    fn place(&self, _: Room, size: Size, children: &mut Children<'_>) {
        let room = Room::new(Extent::AtMost(size.width), Extent::Free);
        let child = children.first().expect("a child");
        let Size { width, height } = children.size_in(child, room, size.into());
        children.place(child, [0.0, 0.0, width, height]);
    }
}

fn size_in(rules: Option<Rc<dyn Arrange>>, plan: &Plan) -> [f32; 2] {
    let mut plan = plan.clone();
    let mut live = LiveTree::default();
    let child = live.plant(&mut plan);
    let mut style = Style::new(Axis::Vertical);
    style.align = Align::Start;
    style.set(Side::Width, Length::Points(WINDOW[0]));
    style.set(Side::Height, Length::Points(WINDOW[1]));
    let root = live.words.of.len();
    live.words.of.push(Vec::new());
    let tree: &mut Tree = &mut live.tree;
    tree.insert(root, style, false);
    tree.arrange(root, rules);
    tree.append(root, child);
    tree.compute_on(Grid::new(1024.0), root, WINDOW, &mut live.words);
    let [_, _, width, height] = tree.rect(child);
    [width, height]
}

// Flexbox works out a side by the ratio before the limits and the padding of the other one, and with
// none given.
fn has_plain_ratio(plan: &Plan) -> bool {
    let says = |side| plan.style.length(side) != Length::Auto;
    let has_one_side = says(Side::Width) != says(Side::Height);
    let limits = [
        Side::MinWidth,
        Side::MinHeight,
        Side::MaxWidth,
        Side::MaxHeight,
    ];
    let has_limits = limits.into_iter().any(says) || plan.style.spaces.padding != [0.0; 4];
    plan.style.ratio == 0.0 || has_one_side && !has_limits
}

#[test]
fn a_child_is_as_large_as_it_says_wherever_rules_put_it() {
    let sizes = |plan: &Plan| [size_in(Some(Rc::new(Alone)), plan), size_in(None, plan)];
    let is_wrong = |plan: &Plan| {
        let [rules, flexbox] = sizes(plan);
        let is_other = (0..2).any(|axis| (rules[axis] - flexbox[axis]).abs() > 0.01);
        is_other && has_plain_ratio(plan)
    };
    for seed in seeds(10_000) {
        let mut plan = Grower::new(seed, KNOWN.to_vec()).grow(2);
        plan.style.align_self = None;
        if is_wrong(&plan) {
            let less = shrink(plan, is_wrong);
            let [rules, flexbox] = sizes(&less);
            let plan = format_plan(&less, 0);
            panic!("seed {seed}\n{plan}rules {rules:?} flexbox {flexbox:?}");
        }
    }
}

#[test]
fn rules_do_not_get_to_know_of_what_covers_the_element() {
    let mut tree = Tree::default();
    let [root, cover, child] = [0, 1, 2];
    let mut over = Style::new(Axis::Vertical);
    over.absolute = true;
    for side in [Side::Left, Side::Top, Side::Right, Side::Bottom] {
        over.set(side, Length::Points(0.0));
    }
    let mut small = Style::new(Axis::Vertical);
    small.set(Side::Width, Length::Points(40.0));
    small.set(Side::Height, Length::Points(30.0));
    let column = Style::new(Axis::Vertical);
    for (node, style) in [(root, column), (cover, over), (child, small)] {
        tree.insert(node, style, false);
    }
    tree.link(cover, child);
    tree.adopt(root, [cover, child]);
    tree.arrange(root, Some(Rc::new(Alone)));
    tree.cover(cover);
    for has_rules in [true, false] {
        if !has_rules {
            tree.arrange(root, None);
        }
        tree.compute(root, WINDOW, 1.0, &mut ());
        let [_, _, width, height] = tree.rect(root);
        assert_eq!(tree.rect(cover), [0.0, 0.0, width, height]);
        assert_eq!(tree.rect(child), [0.0, 0.0, 40.0, 30.0]);
    }
}
