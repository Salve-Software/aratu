//! The tasks. The ones that are done come after the others.

use aratu::{Signal, batch, signal};

pub(crate) const SAMPLES: [&str; 9] = [
    "Look up when the tide is low",
    "Fill the water bottles",
    "Find the mask and the snorkel",
    "Put on sunscreen, twenty minutes before leaving and again every two hours",
    "Charge the camera",
    "Ask the neighbors for the big umbrella",
    "Cut some fruit",
    "Bring a bag for the trash",
    "Tell somebody where we are going and when we will be back",
];

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Task {
    pub(crate) id: u32,
    pub(crate) text: String,
    pub(crate) is_done: bool,
}

#[derive(Clone, Copy)]
pub(crate) struct Tasks {
    all: Signal<Vec<Task>>,
    next_id: Signal<u32>,
}

impl Tasks {
    pub(crate) fn new(count: usize) -> Self {
        let tasks = (0..).zip(SAMPLES.into_iter().cycle()).take(count);
        let tasks = tasks.map(|(id, text)| Task {
            id,
            text: text.to_owned(),
            is_done: false,
        });
        Self {
            all: signal(tasks.collect()),
            next_id: signal(u32::try_from(count).unwrap_or(u32::MAX)),
        }
    }

    pub(crate) fn add(self, text: &str) {
        let text = text.trim();
        if text.is_empty() {
            return;
        }
        let task = Task {
            id: self.next_id.get_untracked(),
            text: text.to_owned(),
            is_done: false,
        };
        batch(|| {
            self.next_id.set(task.id + 1);
            self.all.update(|all| all.insert(0, task));
        });
    }

    pub(crate) fn toggle(self, id: u32) {
        self.all.update(|all| {
            if let Some(index) = all.iter().position(|task| task.id == id) {
                let mut task = all.remove(index);
                task.is_done = !task.is_done;
                let first_done = all.partition_point(|task| !task.is_done);
                all.insert(first_done, task);
            }
        });
    }

    pub(crate) fn put(self, from: usize, to: usize) {
        self.all.update(|all| {
            let task = all.remove(from);
            let first_done = all.partition_point(|task| !task.is_done);
            let to = if task.is_done {
                to.max(first_done)
            } else {
                to.min(first_done)
            };
            all.insert(to, task);
        });
    }

    pub(crate) fn remove(self, id: u32) {
        self.all.update(|all| all.retain(|task| task.id != id));
    }

    pub(crate) fn at(self, index: usize) -> Option<Task> {
        self.all.with(|all| all.get(index).cloned())
    }

    pub(crate) fn id_at(self, index: usize) -> Option<u32> {
        self.all.with(|all| all.get(index).map(|task| task.id))
    }

    pub(crate) fn len(self) -> usize {
        self.all.with(Vec::len)
    }

    pub(crate) fn remaining(self) -> usize {
        self.all
            .with(|all| all.partition_point(|task| !task.is_done))
    }
}
