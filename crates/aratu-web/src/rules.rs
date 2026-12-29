//! Where a page may go by itself, as its app says. It is asked on the thread of the web view.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use aratu_ui::Sender;

use crate::address::{Place, is_same_page};
use crate::event::PageEvent;

type Catches = Box<dyn Fn(&str) -> bool + Send>;

#[derive(Default)]
struct Known {
    loaded: Vec<String>,
    rules: Vec<Catches>,
}

#[derive(Clone, Default)]
pub(crate) struct Rules(Arc<Mutex<Known>>);

impl Rules {
    fn lock(&self) -> MutexGuard<'_, Known> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(crate) fn stop_at(&self, places: Vec<Place>) {
        let catches = move |address: &str| places.iter().any(|place| place.has(address));
        self.lock().rules.push(Box::new(catches));
    }

    pub(crate) fn stay_within(&self, places: Vec<Place>) {
        let catches = move |address: &str| {
            let address = address.strip_prefix("blob:").unwrap_or(address);
            !places.iter().any(|place| place.has(address))
        };
        self.lock().rules.push(Box::new(catches));
    }

    // What the app loads itself is free, also if the page goes there again.
    pub(crate) fn allow(&self, address: &str) {
        let mut known = self.lock();
        if !known
            .loaded
            .iter()
            .any(|loaded| is_same_page(loaded, address))
        {
            known.loaded.push(address.to_owned());
        }
    }

    pub(crate) fn rule_against(&self, address: &str) -> Option<usize> {
        let known = self.lock();
        let is_empty = address.is_empty() || address.starts_with("about:");
        if is_empty || known.rules.is_empty() {
            return None;
        }
        let is_free = || {
            known
                .loaded
                .iter()
                .any(|loaded| is_same_page(loaded, address))
        };
        let rule = known.rules.iter().position(|catches| catches(address));
        rule.filter(|_| !is_free())
    }

    pub(crate) fn catch_and_tell(&self, address: &str, events: &Sender<PageEvent>) -> bool {
        let caught = self.rule_against(address);
        if let Some(rule) = caught {
            let address = address.to_owned();
            events.send(PageEvent::Caught { rule, address });
        }
        caught.is_some()
    }
}
