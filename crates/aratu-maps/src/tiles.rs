//! Where the images of a map come from.

use std::ops::RangeInclusive;
use std::rc::Rc;

use aratu_ui::ImageSource;

const SIDE: f32 = 256.0;
const ZOOMS: RangeInclusive<u8> = 0..=19;

/// One of the images of a map: at the zoom `z` there are 2 to the `z` of them from west to east, by `x`,
/// and as many from north to south, by `y`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Tile {
    pub z: u8,
    pub x: u32,
    pub y: u32,
}

/// The images that a map is made of, from a server, the disk or the app itself.
#[derive(Clone)]
pub struct Tiles {
    pub(crate) image: Rc<dyn Fn(Tile) -> ImageSource>,
    pub(crate) side: f32,
    pub(crate) zooms: RangeInclusive<u8>,
    pub(crate) credit: Option<String>,
}

impl Tiles {
    /// Tiles whose image is what a function returns, which may read signals, such as whether it is dark.
    pub fn new(image: impl Fn(Tile) -> ImageSource + 'static) -> Self {
        Self {
            image: Rc::new(image),
            side: SIDE,
            zooms: ZOOMS,
            credit: None,
        }
    }

    /// Tiles of a server, by an address with `{z}`, `{x}` and `{y}` in it. Whoever makes the map says what
    /// has to be in it more, such as a key, and what `credit` they ask for.
    pub fn url(address: &str) -> Self {
        let address = address.to_owned();
        Self::new(move |tile| {
            let address = address.replace("{z}", &tile.z.to_string());
            let address = address.replace("{x}", &tile.x.to_string());
            ImageSource::url(address.replace("{y}", &tile.y.to_string()))
        })
    }

    /// Sets how many points wide a tile is shown: 256 by default, also for one that has 512 pixels, which
    /// is sharp on a phone then.
    pub fn side(mut self, points: f32) -> Self {
        self.side = points.max(1.0);
        self
    }

    /// Sets for which zooms there are tiles, 0 to 19 by default. A map goes two farther with the last ones.
    pub fn zooms(mut self, zooms: RangeInclusive<u8>) -> Self {
        self.zooms = zooms;
        self
    }

    /// Writes who made the map in its corner, which most of them ask for.
    pub fn credit(mut self, words: impl Into<String>) -> Self {
        self.credit = Some(words.into());
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_address_has_the_numbers_of_its_tile() {
        let tiles = Tiles::url("https://tiles.example/{z}/{x}/{y}@2x.png?key=7");
        let tile = Tile {
            z: 13,
            x: 2_991,
            y: 4_749,
        };
        let expected = ImageSource::url("https://tiles.example/13/2991/4749@2x.png?key=7");
        assert_eq!((tiles.image)(tile), expected);
    }
}
