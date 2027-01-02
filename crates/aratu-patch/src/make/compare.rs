//! Which parts of a build another one has too. Two parts are the same if they do the same, and so does all that they
//! lead to. Names do not count: a compiler numbers what it makes, and does it anew each time.

use std::collections::{HashMap, HashSet};
use std::hash::{DefaultHasher, Hash, Hasher};

use super::atoms::{Atom, Atoms, Kind, Reference, Target};

const NO_EFFECT: [u8; 4] = 0xd503_201f_u32.to_le_bytes();

pub(super) struct Compared {
    pub(super) twins: Vec<Vec<usize>>,
}

pub(super) fn compare(builds: [&Atoms<'_>; 2], anew: &[&str]) -> Compared {
    let [of_store, of_new] = signs_of(builds, anew);
    let mut by_sign: HashMap<u64, Vec<usize>> = HashMap::new();
    for (number, sign) in of_store.iter().enumerate() {
        by_sign.entry(*sign).or_default().push(number);
    }
    let twins = |sign: &u64| by_sign.get(sign).cloned().unwrap_or_default();
    Compared {
        twins: of_new.iter().map(twins).collect(),
    }
}

impl Compared {
    pub(super) fn is_changed(&self, number: usize) -> bool {
        self.twins[number].is_empty()
    }
}

// Each round tells apart what leads to parts that the last one told apart, until one finds nothing more.
fn signs_of(builds: [&Atoms<'_>; 2], anew: &[&str]) -> [Vec<u64>; 2] {
    let known = Variables::of(builds, anew);
    let mut signs = [0, 1].map(|build| {
        let atoms = builds[build].all.iter().enumerate();
        atoms
            .map(|(number, atom)| sign_alone(atom, known.identity_of(atom, (build, number))))
            .collect::<Vec<_>>()
    });
    let mut count = 0;
    loop {
        let all: HashSet<u64> = signs.iter().flatten().copied().collect();
        if all.len() == count {
            return signs;
        }
        count = all.len();
        signs = [0, 1].map(|build| {
            let atoms = builds[build].all.iter().zip(&signs[build]);
            atoms
                .map(|(atom, sign)| sign_with_others(atom, *sign, &signs[build]))
                .collect()
        });
    }
}

fn sign_alone(atom: &Atom<'_>, identity: Option<Identity<'_>>) -> u64 {
    let size = has_a_size(atom).then_some(atom.size);
    let mut hasher = DefaultHasher::new();
    if let Some(end) = atom.end_of_app() {
        end.hash(&mut hasher);
        return hasher.finish();
    }
    let content = atom.without_what_fills_it();
    (atom.kind, atom.is_for_system, size, content, identity).hash(&mut hasher);
    for reference in &atom.references {
        (reference.at, reference.sort, reference.away).hash(&mut hasher);
        if let Target::Name { name, .. } = reference.to {
            name.hash(&mut hasher);
        }
    }
    hasher.finish()
}

fn sign_with_others(atom: &Atom<'_>, own: u64, signs: &[u64]) -> u64 {
    if atom.end_of_app().is_some() {
        return own;
    }
    let mut hasher = DefaultHasher::new();
    own.hash(&mut hasher);
    for reference in &atom.references {
        if let Target::Atom(number) = reference.to {
            signs[number].hash(&mut hasher);
        }
    }
    hasher.finish()
}

pub(super) fn is_another([before, after]: [&Atoms<'_>; 2], number: usize) -> bool {
    let name = after.all[number].name();
    let other = name.and_then(|name| before.named.get(name));
    other.is_none_or(|other| is_other_part([before, after], [*other, number]))
}

fn is_other_part(builds: [&Atoms<'_>; 2], numbers: [usize; 2]) -> bool {
    let [one, other] = [0, 1].map(|build| &builds[build].all[numbers[build]]);
    let is_alike = one.references.len() == other.references.len()
        && one.without_what_fills_it() == other.without_what_fills_it();
    let mut pairs = one.references.iter().zip(&other.references);
    !is_alike
        || pairs.any(|(one, other)| match (one.to, other.to) {
            (Target::Atom(one), Target::Atom(other)) => {
                let [first, second] = [&builds[0].all[one], &builds[1].all[other]];
                let is_own = first.name().is_none() && second.name().is_none();
                is_own && is_other_part(builds, [one, other])
            }
            _ => false,
        })
}

#[derive(Hash)]
enum Identity<'a> {
    Name(&'a str),
    Alone(usize, usize),
}

// Two variables are not the same one because they begin alike, nor are two constants that have names: somebody can ask
// where they are. A number after a name is only good among the same ones.
struct Variables<'a, 'b> {
    names: [HashMap<&'a str, Vec<&'a str>>; 2],
    anew: &'b [&'b str],
}

impl<'a, 'b> Variables<'a, 'b> {
    fn of(builds: [&Atoms<'a>; 2], anew: &'b [&'b str]) -> Self {
        let names = builds.map(|atoms| {
            let mut names: HashMap<_, Vec<_>> = HashMap::new();
            let variables = atoms.all.iter().filter(|atom| atom.is_one_of_its_own());
            for name in variables.filter_map(Atom::name) {
                names.entry(without_number(name)).or_default().push(name);
            }
            for names in names.values_mut() {
                names.sort_unstable();
            }
            names
        });
        Self { names, anew }
    }

    fn identity_of(&self, atom: &Atom<'a>, place: (usize, usize)) -> Option<Identity<'a>> {
        if !atom.is_one_of_its_own() {
            return None;
        }
        if atom.is_variable_of(self.anew) && atom.can_be_anew() {
            return Some(Identity::Alone(place.0, place.1));
        }
        let known = |name: &'a str| {
            let common = without_number(name);
            let [before, after] = [0, 1].map(|build| self.names[build].get(common));
            match (before?, after?) {
                (before, after) if before == after => Some(name),
                (before, after) if before.len() == 1 && after.len() == 1 => Some(common),
                _ => None,
            }
        };
        let name = atom.name().and_then(known);
        Some(name.map_or(Identity::Alone(place.0, place.1), Identity::Name))
    }
}

fn without_number(name: &str) -> &str {
    let name_alone = name.trim_end_matches(|letter: char| letter.is_ascii_digit());
    name_alone.strip_suffix('.').unwrap_or(name)
}

fn has_a_size(atom: &Atom<'_>) -> bool {
    !matches!(atom.kind, Kind::Code | Kind::Constant)
}

impl Atom<'_> {
    pub(super) fn is_one_of_its_own(&self) -> bool {
        has_a_size(self) || self.kind == Kind::Constant && self.name().is_some()
    }

    pub(super) fn is_alike(&self, other: &Atom<'_>) -> bool {
        let is_same = |(own, other): (&Reference<'_>, &Reference<'_>)| {
            (own.at, own.sort, own.away) == (other.at, other.sort, other.away)
        };
        let name = |atom: &Atom<'_>| {
            let own = atom.name().filter(|_| atom.is_one_of_its_own());
            own.map(|name| without_number(name).to_owned())
        };
        (self.kind, self.is_for_system) == (other.kind, other.is_for_system)
            && (!has_a_size(self) || self.size == other.size)
            && self.without_what_fills_it() == other.without_what_fills_it()
            && self.references.len() == other.references.len()
            && self.references.iter().zip(&other.references).all(is_same)
            && name(self) == name(other)
    }

    fn without_what_fills_it(&self) -> &[u8] {
        let mut content = &*self.content;
        if self.kind == Kind::Code {
            while let Some(shorter) = content.strip_suffix(&NO_EFFECT) {
                content = shorter;
            }
            return content;
        }
        let end = content.iter().rposition(|byte| *byte != 0);
        &content[..end.map_or(0, |last| last + 1)]
    }
}
