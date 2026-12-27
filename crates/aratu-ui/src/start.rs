//! The way back to where a tab began, for a second tap on it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use aratu_reactive::{context, on_cleanup, provide};

type GoBack = Rc<dyn Fn() -> bool>;

/// The stacks of a tab, which go back to their first screen when the tab is tapped again.
#[derive(Clone, Default)]
pub struct TabStart {
    stacks: Rc<RefCell<Vec<(u32, GoBack)>>>,
    count: Rc<Cell<u32>>,
}

impl TabStart {
    /// Has the stacks that are mounted in this scope go back with the others.
    pub fn provide(&self) {
        provide(self.clone());
    }

    /// Goes back to the first screen, or to the top of it if that is what is shown.
    pub fn show(&self) {
        let stacks = self.stacks.borrow().clone();
        let has_gone_back = stacks.iter().any(|(_, go_back)| go_back());
        if !has_gone_back {
            crate::scroll_to_top();
        }
    }
}

pub(crate) fn add_to_tab(go_back: impl Fn() -> bool + 'static) {
    let Some(tab) = context::<TabStart>() else {
        return;
    };
    let id = tab.count.get();
    tab.count.set(id + 1);
    tab.stacks.borrow_mut().push((id, Rc::new(go_back)));
    on_cleanup(move || tab.stacks.borrow_mut().retain(|(other, _)| *other != id));
}
