//! The names on the way to a shape, from the outside in, and which of them a color is for.

use std::collections::HashSet;

use crate::model::{Content, Layer, Movie, NameId, Shape};

const BETWEEN: char = '/';

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Rule {
    Name(NameId),
    EndOfAWay(String),
    Nothing,
}

impl Rule {
    pub(crate) fn of(text: &str, movie: &Movie) -> Self {
        match movie.id_of(text) {
            Some(name) => Self::Name(name),
            None if text.contains(BETWEEN) => Self::EndOfAWay(text.to_owned()),
            None => Self::Nothing,
        }
    }

    pub(crate) fn is_for(&self, way: &[NameId], movie: &Movie) -> bool {
        match self {
            Self::Name(name) => way.last() == Some(name),
            Self::EndOfAWay(text) => is_the_end(text, way, movie),
            Self::Nothing => false,
        }
    }
}

// From the last name to the first, as a name may have the sign in it. What has no name is left out.
fn is_the_end(text: &str, way: &[NameId], movie: &Movie) -> bool {
    if way.last().is_none_or(|name| *name == 0) {
        return false;
    }
    let mut left = text;
    for name in way.iter().rev().filter(|name| **name != 0) {
        let Some(before) = left.strip_suffix(movie.name(*name)) else {
            return false;
        };
        if before.is_empty() {
            return true;
        }
        let Some(before) = before.strip_suffix(BETWEEN) else {
            return false;
        };
        left = before;
    }
    false
}

impl Movie {
    pub(crate) fn has_what(&self, rule: &Rule) -> bool {
        let mut is_found = false;
        self.go_all_ways(&mut |way| is_found |= rule.is_for(way, self));
        is_found
    }

    pub(crate) fn ways(&self) -> Vec<String> {
        let (mut ways, mut known) = (Vec::new(), HashSet::new());
        self.go_all_ways(&mut |way| {
            let names = way.iter().filter(|name| **name != 0);
            let names: Vec<_> = names.map(|name| self.name(*name)).collect();
            let way = names.join(&BETWEEN.to_string());
            if known.insert(way.clone()) {
                ways.push(way);
            }
        });
        ways
    }

    fn go_all_ways(&self, visit: &mut dyn FnMut(&[NameId])) {
        self.go_through_layers(&self.layers, &mut Vec::new(), visit);
    }

    fn go_through_layers(
        &self,
        layers: &[Layer],
        way: &mut Vec<NameId>,
        visit: &mut dyn FnMut(&[NameId]),
    ) {
        for layer in layers {
            way.push(layer.name);
            if layer.name != 0 {
                visit(way);
            }
            match layer.content {
                Content::Shapes(shapes) => self.go_through_shapes(shapes, way, visit),
                Content::Layers(nested) => {
                    self.go_through_layers(&self.comps[nested.comp], way, visit);
                }
                Content::Nothing | Content::Picture(_) => {}
            }
            way.pop();
        }
    }

    fn go_through_shapes(
        &self,
        shapes: usize,
        way: &mut Vec<NameId>,
        visit: &mut dyn FnMut(&[NameId]),
    ) {
        for shape in &self.shapes[shapes] {
            let (name, inside) = match shape {
                Shape::Group(group) => (group.name, Some(group.shapes)),
                Shape::Style(style) => (style.names[0], None),
                _ => continue,
            };
            way.push(name);
            if name != 0 {
                visit(way);
            }
            if let Some(inside) = inside {
                self.go_through_shapes(inside, way, visit);
            }
            way.pop();
        }
    }
}
