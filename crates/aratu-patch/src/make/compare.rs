//! Which parts of a build another one has too. A compiler counts what has no name of its own, so that is known by
//! what it does.

use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};

use super::atoms::{Atom, Atoms, Kind, Target};

const NO_EFFECT: [u8; 4] = 0xd503_201f_u32.to_le_bytes();
const MOST_ROUNDS: usize = 12;
const IN_A_CIRCLE: Sign = [0, 0];

type Sign = [u64; 2];
type Names<'a> = HashMap<&'a str, &'a str>;

pub(super) struct Compared {
    pub(super) twins: Vec<Option<usize>>,
    pub(super) is_changed: Vec<bool>,
}

#[derive(Hash)]
enum Called<'a> {
    Name(&'a str),
    Sign(Sign),
}

struct Signs<'a, 'b> {
    atoms: &'b Atoms<'a>,
    names: &'b Names<'a>,
    known: Vec<Option<Sign>>,
}

pub(super) fn compare<'a>(before: &Atoms<'a>, after: &Atoms<'a>) -> Compared {
    let store = Store::new(before);
    let mut names = Names::new();
    let mut twins = store.twins_of(after, &names);
    for _ in 0..MOST_ROUNDS {
        let told = names_in_store(before, after, &twins);
        if told == names {
            break;
        }
        names = told;
        twins = store.twins_of(after, &names);
    }
    loop {
        let told = names_in_store(before, after, &twins);
        let count = names.len();
        names.retain(|name, other| told.get(name) == Some(other));
        if names.len() == count {
            break;
        }
        twins = store.twins_of(after, &names);
    }
    let is_changed = with_all_that_lead_there(after, &twins);
    Compared { twins, is_changed }
}

struct Store<'a, 'b> {
    atoms: &'b Atoms<'a>,
    signs: Vec<Sign>,
    by_sign: HashMap<(Kind, Sign), usize>,
}

impl<'a, 'b> Store<'a, 'b> {
    fn new(atoms: &'b Atoms<'a>) -> Self {
        let signs = Signs::all(atoms, &Names::new());
        let mut by_sign = HashMap::new();
        for (number, (atom, sign)) in atoms.all.iter().zip(&signs).enumerate() {
            by_sign.entry((atom.kind, *sign)).or_insert(number);
        }
        Self {
            atoms,
            signs,
            by_sign,
        }
    }

    // Two values that change are not the same one because they begin alike.
    fn twins_of(&self, after: &Atoms<'a>, names: &Names<'a>) -> Vec<Option<usize>> {
        let signs = Signs::all(after, names);
        let twin = |(atom, sign): (&Atom<'a>, Sign)| {
            let of_name = atom.name().and_then(|name| self.atoms.named.get(name));
            let is_same = |other: &&usize| {
                self.atoms.all[**other].kind == atom.kind && self.signs[**other] == sign
            };
            if let Some(other) = of_name.filter(is_same) {
                return Some(*other);
            }
            let is_by_content = matches!(atom.kind, Kind::Code | Kind::Constant);
            let other = self.by_sign.get(&(atom.kind, sign));
            other.filter(|_| is_by_content).copied()
        };
        after.all.iter().zip(signs).map(twin).collect()
    }
}

fn names_in_store<'a>(before: &Atoms<'a>, after: &Atoms<'a>, twins: &[Option<usize>]) -> Names<'a> {
    let other_name = |(atom, twin): (&Atom<'a>, &Option<usize>)| {
        let names = (atom.name()?, before.all[(*twin)?].name()?);
        (names.0 != names.1).then_some(names)
    };
    after.all.iter().zip(twins).filter_map(other_name).collect()
}

fn with_all_that_lead_there(atoms: &Atoms<'_>, twins: &[Option<usize>]) -> Vec<bool> {
    let mut users: Vec<Vec<usize>> = vec![Vec::new(); atoms.all.len()];
    for (user, atom) in atoms.all.iter().enumerate() {
        for reference in &atom.references {
            if let Target::Atom(number) = reference.to {
                users[number].push(user);
            }
        }
    }
    let mut is_changed: Vec<bool> = twins.iter().map(Option::is_none).collect();
    let mut left: Vec<usize> = (0..twins.len()).filter(|one| is_changed[*one]).collect();
    while let Some(number) = left.pop() {
        for user in &users[number] {
            if !std::mem::replace(&mut is_changed[*user], true) {
                left.push(*user);
            }
        }
    }
    is_changed
}

impl<'a, 'b> Signs<'a, 'b> {
    fn all(atoms: &'b Atoms<'a>, names: &'b Names<'a>) -> Vec<Sign> {
        let mut signs = Self {
            atoms,
            names,
            known: vec![None; atoms.all.len()],
        };
        (0..atoms.all.len())
            .map(|number| signs.of(number))
            .collect()
    }

    fn of(&mut self, number: usize) -> Sign {
        if let Some(sign) = self.known[number] {
            return sign;
        }
        self.known[number] = Some(IN_A_CIRCLE);
        let atom = &self.atoms.all[number];
        let mut references: Vec<_> = atom
            .references
            .iter()
            .map(|reference| {
                let called = self.called(reference.to);
                (reference.at, reference.sort, called, reference.away)
            })
            .collect();
        references.sort_by_key(|(at, ..)| *at);
        let content = without_what_fills_it(atom);
        let size = has_a_size(atom).then_some(atom.size);
        let sign = [1_u8, 2].map(|half| {
            let mut hasher = DefaultHasher::new();
            (half, atom.is_for_system, size, content, &references).hash(&mut hasher);
            hasher.finish()
        });
        self.known[number] = Some(sign);
        sign
    }

    fn called(&mut self, to: Target<'a>) -> Called<'a> {
        let number = match to {
            Target::Name { name, .. } => return Called::Name(name),
            Target::Atom(number) => number,
        };
        match self.atoms.all[number].name() {
            Some(name) => Called::Name(self.names.get(name).copied().unwrap_or(name)),
            None => Called::Sign(self.of(number)),
        }
    }
}

fn has_a_size(atom: &Atom<'_>) -> bool {
    !matches!(atom.kind, Kind::Code | Kind::Constant)
}

// What comes after a part in the file can move it to an address that is round, and does not belong to it.
fn without_what_fills_it<'b>(atom: &'b Atom<'_>) -> &'b [u8] {
    let mut content = &*atom.content;
    if atom.kind == Kind::Code {
        while let Some(shorter) = content.strip_suffix(&NO_EFFECT) {
            content = shorter;
        }
        return content;
    }
    let end = content.iter().rposition(|byte| *byte != 0);
    &content[..end.map_or(0, |last| last + 1)]
}
