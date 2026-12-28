//! Columns that lie as what they show, beside the same tree with their children in their place.

use super::plans::{Plan, Random, nodes, shrink};
use super::taffy::are_near;
use super::{LiveTree, seeds};
use crate::grid::Grid;
use crate::{Axis, Joins, Length, Side, Style, Tree};

const WINDOW: [f32; 2] = [300.0, 400.0];

fn column(gap: Length) -> Style {
    let mut style = Style::new(Axis::Vertical);
    style.shrink = 0.0.into();
    style.set(Side::RowGap, gap);
    style
}

fn line() -> Plan {
    let mut style = Style::new(Axis::Horizontal);
    style.absolute = true;
    for (side, length) in [(Side::Left, 16.0), (Side::Right, 0.0), (Side::Top, 0.0)] {
        style.set(side, Length::Points(length));
    }
    style.set(Side::Height, Length::Points(1.0));
    Plan {
        style,
        joins: Joins::Neighbors,
        ..Plan::default()
    }
}

// A text, a separator, or a row with a line that shows only under another row.
fn leaf(random: &mut Random) -> Plan {
    let joins = random.pick(&[Joins::Nothing, Joins::Neighbors, Joins::Edges, Joins::Edges]);
    let count = 1 + random.below(6);
    let words = (0..count).map(|_| random.between(20, 90)).collect();
    let mut plan = Plan {
        joins,
        style: column(Length::Points(0.0)),
        ..Plan::default()
    };
    plan.style.hidden = random.one_in(5);
    if random.one_in(6) {
        let margin = Length::Points(random.between(1, 9));
        plan.style.set(random.pick(&Side::MARGINS), margin);
    }
    if joins == Joins::Edges {
        let text = Plan {
            words,
            ..Plan::default()
        };
        plan.children = vec![line(), text];
    } else {
        plan.words = words;
    }
    plan
}

fn group(random: &mut Random, gap: Length, depth: u32) -> Plan {
    let count = random.below(5);
    let inside = |_| match depth {
        0 => leaf(random),
        _ if random.one_in(3) => group(random, gap, depth - 1),
        _ => leaf(random),
    };
    let mut plan = Plan {
        style: column(gap),
        is_group: true,
        children: (0..count).map(inside).collect(),
        ..Plan::default()
    };
    plan.style.hidden = is_empty(&plan);
    plan
}

// One that is there has a gap at both sides, also with nothing in it.
fn is_empty(group: &Plan) -> bool {
    group.children.iter().all(|child| child.style.hidden)
}

fn card(random: &mut Random) -> Plan {
    let gap = Length::Points(random.pick(&[0.0, 7.0, 12.0]));
    let mut plan = group(random, gap, 2);
    plan.is_group = false;
    pad(random, &mut plan.style);
    plan.style.hidden = false;
    plan
}

fn pad(random: &mut Random, style: &mut Style) {
    for side in Side::PADDINGS {
        let padding = if random.one_in(4) {
            0.0
        } else {
            random.between(4, 24)
        };
        style.set(side, Length::Points(padding));
    }
    if random.one_in(3) {
        style.set(Side::Width, Length::Points(random.between(120, 260)));
    }
}

fn without_groups(plan: &Plan) -> Plan {
    let mut flat = plan.clone();
    let children = std::mem::take(&mut flat.children).into_iter();
    flat.children = (children.map(|child| without_groups(&child)))
        .flat_map(|child| {
            if child.is_group {
                child.children
            } else {
                vec![child]
            }
        })
        .collect();
    flat
}

fn places_of_leaves(live: &mut LiveTree, plan: &Plan) -> Vec<[f32; 4]> {
    live.places(plan, WINDOW, Grid::default());
    let mut places = Vec::new();
    add_leaves(&live.tree, plan, [0.0; 2], &mut places);
    places
}

fn add_leaves(tree: &Tree, plan: &Plan, [left, top]: [f32; 2], places: &mut Vec<[f32; 4]>) {
    if plan.style.hidden {
        return;
    }
    let [x, y, width, height] = tree.rect(plan.node);
    let at = [left + x, top + y];
    if !plan.is_group {
        places.push([at[0], at[1], width, height]);
    }
    for child in &plan.children {
        add_leaves(tree, child, at, places);
    }
}

fn anew(plan: &Plan) -> Vec<[f32; 4]> {
    let (mut live, mut plan) = (LiveTree::default(), plan.clone());
    live.plant(&mut plan);
    places_of_leaves(&mut live, &plan)
}

fn differs(plan: &Plan) -> bool {
    !are_near(&anew(plan), &anew(&without_groups(plan)))
}

fn may_be_grown(plan: &Plan) -> bool {
    let style = &plan.style;
    let is_stiff = style.absolute || !plan.words.is_empty() || style.shrink == 0.0.into();
    let is_shown_for_nothing = plan.is_group && is_empty(plan) && !style.hidden;
    is_stiff && !is_shown_for_nothing && plan.children.iter().all(may_be_grown)
}

fn told(plan: &Plan) -> String {
    let inside = plan.children.iter().map(told).collect::<Vec<_>>().join(" ");
    let hidden = if plan.style.hidden { "-" } else { "" };
    match (plan.is_group, plan.joins) {
        (true, _) => format!("{hidden}[{inside}]"),
        (_, Joins::Nothing) if plan.words.is_empty() => {
            format!(
                "{:?} {:?} {inside}",
                plan.style.spaces.padding,
                plan.style.gaps()
            )
        }
        (_, Joins::Nothing) => format!("{hidden}text"),
        (_, Joins::Neighbors) => format!("{hidden}line"),
        (_, Joins::Edges) => format!("{hidden}row"),
    }
}

#[test]
fn a_group_lies_as_its_children_would_without_it() {
    for seed in seeds(20_000) {
        let plan = card(&mut Random::new(seed));
        if differs(&plan) {
            let less = shrink(plan, |plan| {
                !plan.is_group && may_be_grown(plan) && differs(plan)
            });
            let [with, without] = [&less, &without_groups(&less)].map(anew);
            let less = told(&less);
            panic!("seed {seed}: {less}\nwith:    {with:?}\nwithout: {without:?}");
        }
    }
}

fn nth<'a>(plan: &'a mut Plan, at: &mut u32) -> Option<&'a mut Plan> {
    if *at == 0 {
        return Some(plan);
    }
    *at -= 1;
    plan.children.iter_mut().find_map(|child| nth(child, at))
}

fn join_around(tree: &mut Tree, mut changed: usize) {
    while let Some(around) = tree.follow_child(changed) {
        changed = around;
    }
}

fn hide_empty_groups(tree: &mut Tree, plan: &mut Plan) {
    for child in &mut plan.children {
        hide_empty_groups(tree, child);
    }
    let is_empty = is_empty(plan);
    if plan.is_group && plan.style.hidden != is_empty {
        plan.style.hidden = is_empty;
        tree.hide(plan.node, is_empty);
        join_around(tree, plan.node);
    }
}

fn change(random: &mut Random, plan: &mut Plan, live: &mut LiveTree) {
    let mut all = Vec::new();
    nodes(plan, &mut all);
    let gap = plan.style.length(Side::RowGap);
    let at = random.below(all.len() as u32);
    let it = nth(plan, &mut { at }).expect("a box that is there");
    let is_column = it.is_group || at == 0;
    match random.below(5) {
        0 if at == 0 => {
            pad(random, &mut it.style);
            live.tree.restyle(it.node, it.style);
        }
        1 | 2 if is_column => {
            let mut child = if random.one_in(3) {
                group(random, gap, 0)
            } else {
                leaf(random)
            };
            let node = live.plant(&mut child);
            let place = random.below(it.children.len() as u32 + 1) as usize;
            match it.children.get(place) {
                Some(next) => live.tree.insert_before(next.node, node),
                None => live.tree.append(it.node, node),
            }
            it.children.insert(place, child);
            join_around(&mut live.tree, node);
        }
        3 if is_column && !it.children.is_empty() => {
            let place = random.below(it.children.len() as u32) as usize;
            live.uproot(&it.children.remove(place));
            if live.tree.follow_children(it.node) {
                join_around(&mut live.tree, it.node);
            }
        }
        _ if !is_column && it.joins != Joins::Nothing || !it.words.is_empty() => {
            it.style.hidden = !it.style.hidden;
            live.tree.hide(it.node, it.style.hidden);
            join_around(&mut live.tree, it.node);
        }
        _ => {}
    }
    hide_empty_groups(&mut live.tree, plan);
}

#[test]
fn a_group_that_changed_lies_as_a_new_one() {
    for seed in seeds(4_000) {
        let mut random = Random::new(seed);
        let (mut plan, mut live) = (card(&mut random), LiveTree::default());
        live.plant(&mut plan);
        let mut before = String::new();
        for step in 0..12 {
            let changed = places_of_leaves(&mut live, &plan);
            let fresh = anew(&plan);
            assert!(
                are_near(&changed, &fresh),
                "seed {seed}, step {step}: {before}\nnow: {}\n{changed:?}\n{fresh:?}",
                told(&plan)
            );
            before = told(&plan);
            for _ in 0..=random.below(3) {
                change(&mut random, &mut plan, &mut live);
            }
        }
    }
}
