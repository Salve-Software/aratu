//! Counts the layers that a file shows. A few lines can show a composition a million times, or inside itself.

use super::{Error, MOST_LAYERS};
use crate::model::{Content, Layer, Movie};

const DEEPEST: usize = 24;

// A layer counts as often as it is shown.
#[derive(Clone, Copy, Default)]
struct Extent {
    layers: usize,
    depth: usize,
}

struct Counter<'m> {
    movie: &'m Movie,
    comps: Vec<Option<Extent>>,
}

impl Counter<'_> {
    fn of_all(&mut self, layers: &[Layer], depth: usize) -> Option<Extent> {
        let mut all = Extent::default();
        for at in 0..layers.len() {
            let one = self.of_one(layers, at, depth)?;
            all.layers += one.layers;
            all.depth = all.depth.max(one.depth);
            (all.layers <= MOST_LAYERS).then_some(())?;
        }
        Some(all)
    }

    fn of_one(&mut self, layers: &[Layer], at: usize, depth: usize) -> Option<Extent> {
        (depth <= DEEPEST).then_some(())?;
        let layer = &layers[at];
        let nested = match layer.content {
            Content::Layers(nested) => self.of_comp(nested.comp, depth + 1)?,
            _ => Extent::default(),
        };
        let matte = match layer.matte {
            Some(matte) => self.of_one(layers, matte.layer, depth + 1)?,
            None => Extent::default(),
        };
        Some(Extent {
            layers: 1 + nested.layers + matte.layers,
            depth: 1 + nested.depth.max(matte.depth),
        })
    }

    fn of_comp(&mut self, comp: usize, depth: usize) -> Option<Extent> {
        let extent = if let Some(known) = self.comps[comp] {
            known
        } else {
            let movie = self.movie;
            let found = self.of_all(&movie.comps[comp], depth)?;
            *self.comps[comp].insert(found)
        };
        (depth + extent.depth <= DEEPEST + 1).then_some(extent)
    }
}

pub(super) fn layers_shown(movie: &Movie) -> Result<usize, Error> {
    let comps = vec![None; movie.comps.len()];
    let mut counter = Counter { movie, comps };
    let extent = counter.of_all(&movie.layers, 0);
    extent.map(|all| all.layers).ok_or(Error::TooLarge)
}
