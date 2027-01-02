//! Data of a patch: which parts it has, and where each of them is.

use std::collections::HashMap;

use super::Impossible;
use super::atoms::{Atom, Atoms};
use crate::{Data, To};

#[derive(Default)]
pub(super) struct Region {
    pub(super) order: Vec<usize>,
    pub(super) size: u64,
    pub(super) pointers: Vec<(u64, To)>,
    places: HashMap<usize, u64>,
}

impl Region {
    pub(super) fn place_of(&mut self, number: usize, atom: &Atom<'_>) -> Result<u64, Impossible> {
        if let Some(place) = self.places.get(&number) {
            return Ok(*place);
        }
        let alignment = atom.own_alignment();
        if alignment > Data::ALIGNMENT {
            return Err(Impossible(format!(
                "{} asks for an address that is a multiple of {alignment}",
                atom.told()
            )));
        }
        let place = self.room_for(atom.size, alignment);
        self.places.insert(number, place);
        self.order.push(number);
        Ok(place)
    }

    pub(super) fn known_place_of(&self, number: usize) -> u64 {
        self.places[&number]
    }

    pub(super) fn room_for(&mut self, size: u64, alignment: u64) -> u64 {
        let place = self.size.next_multiple_of(alignment);
        self.size = place + size;
        place
    }

    pub(super) fn content(&self, atoms: &Atoms<'_>) -> Vec<u8> {
        let mut content = vec![0; self.size as usize];
        for number in &self.order {
            let (own, place) = (&atoms.all[*number].content, self.places[number] as usize);
            content[place..place + own.len()].copy_from_slice(own);
        }
        content
    }
}
