//! The screens of a stack: those that are open, from the first one up, and then those that leave.

pub(super) struct Entry<T> {
    pub(super) id: u32,
    pub(super) screen: T,
}

// The one that was on top when others were set, which is seen until the change is over.
#[derive(Clone, Copy)]
struct Moved {
    id: u32,
    place: f32,
}

// Where the stack is when a screen is on top, whether it comes over another one, and whether it fades in
// its place, for a user who asked for less motion.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Place {
    pub(super) at: f32,
    pub(super) is_over_another: bool,
    pub(super) fades: bool,
}

pub(super) struct Screens<T> {
    entries: Vec<Entry<T>>,
    next: u32,
    moved: Option<Moved>,
    pub(super) fade: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Change {
    BelowTheTop,
    Opens,
    Closes,
}

impl<T> Screens<T> {
    pub(super) fn new(screens: impl IntoIterator<Item = T>) -> Self {
        let mut all = Self {
            entries: Vec::new(),
            next: 0,
            moved: None,
            fade: false,
        };
        for screen in screens {
            all.add(screen);
        }
        all
    }

    pub(super) fn count(&self) -> usize {
        self.entries.len()
    }

    pub(super) fn iter(&self) -> impl Iterator<Item = &Entry<T>> {
        self.entries.iter()
    }

    pub(super) fn at(&self, number: usize) -> &Entry<T> {
        &self.entries[number]
    }

    pub(super) fn top(&self, depth: usize) -> Option<u32> {
        self.entries.get(depth - 1).map(|entry| entry.id)
    }

    pub(super) fn add(&mut self, screen: T) {
        let id = self.next;
        self.next += 1;
        self.entries.push(Entry { id, screen });
    }

    pub(super) fn place(&self, id: u32) -> Option<Place> {
        let at = self.entries.iter().position(|entry| entry.id == id)? as f32;
        let at = match self.moved {
            Some(moved) if moved.id == id => moved.place,
            Some(moved) if moved.place == at => f32::NEG_INFINITY,
            _ => at,
        };
        let is_first_one_new = self.moved.is_some_and(|moved| moved.place < 0.0);
        Some(Place {
            at,
            is_over_another: at != 0.0 || is_first_one_new,
            fades: self.fade,
        })
    }

    pub(super) fn has_moved(&self) -> bool {
        self.moved.is_some()
    }

    pub(super) fn drop_closed(&mut self, depth: usize) {
        self.entries.truncate(depth);
        self.moved = None;
    }

    pub(super) fn drop_all_between(&mut self, depth: usize) {
        self.drop_closed(depth);
        self.entries.drain(1..depth - 1);
    }

    pub(super) fn replace(&mut self, screens: Vec<T>, depth: usize) -> Change
    where
        T: PartialEq,
    {
        self.drop_closed(depth);
        let last = self.entries[depth - 1].id;
        let mut before: Vec<_> = self.entries.drain(..).map(Some).collect();
        let mut was_open = false;
        for screen in screens {
            let mut open = before.iter_mut();
            let same = open.find_map(|entry| entry.take_if(|entry| entry.screen == screen));
            was_open = same.is_some();
            match same {
                Some(entry) => self.entries.push(entry),
                None => self.add(screen),
            }
        }
        let top = self.entries.len() - 1;
        if self.entries[top].id == last {
            return Change::BelowTheTop;
        }
        self.entries.extend(before.pop().flatten());
        let (change, place) = if was_open {
            (Change::Closes, top as f32 + 1.0)
        } else {
            (Change::Opens, top as f32 - 1.0)
        };
        self.moved = Some(Moved { id: last, place });
        change
    }
}
