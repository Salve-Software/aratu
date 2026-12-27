//! Links that open the app.

use std::cell::RefCell;
use std::rc::Rc;

use aratu_reactive::{Ignorable, on_cleanup, untrack};

#[cfg(feature = "hosted")]
use crate::apps::Kept;

type Handler = Rc<RefCell<dyn FnMut(&str)>>;

#[derive(Default)]
struct Links {
    last_id: u64,
    handlers: Vec<(u64, Handler)>,
    pending: Vec<String>,
}

thread_local! {
    static LINKS: RefCell<Links> = RefCell::default();
}

/// Called with each link the app is opened with, including the one that started it. The last
/// handler mounted has priority.
pub fn on_link<R: Ignorable>(mut handler: impl FnMut(&str) -> R + 'static) {
    let handler: Handler = Rc::new(RefCell::new(move |link: &str| {
        handler(link);
    }));
    let (id, waiting) = LINKS.with_borrow_mut(|links| {
        links.last_id += 1;
        links.handlers.push((links.last_id, Rc::clone(&handler)));
        (links.last_id, std::mem::take(&mut links.pending))
    });
    on_cleanup(move || LINKS.with_borrow_mut(|links| links.handlers.retain(|(at, _)| *at != id)));
    for link in waiting {
        handle(&handler, &link);
    }
}

#[cfg(feature = "hosted")]
pub(crate) fn keep_per_app(kept: &mut Kept) {
    kept.ref_cell(&LINKS, Links::default());
}

pub(crate) fn reset() {
    let gone = LINKS.with_borrow_mut(|links| {
        links.pending.clear();
        std::mem::take(&mut links.handlers)
    });
    drop(gone);
}

fn handle(handler: &Handler, link: &str) {
    untrack(|| (handler.borrow_mut())(link));
}

pub(crate) fn open(link: &str) {
    let handler = LINKS.with_borrow_mut(|links| {
        let handler = links.handlers.last().map(|(_, handler)| Rc::clone(handler));
        if handler.is_none() {
            links.pending.push(link.to_owned());
        }
        handler
    });
    if let Some(handler) = handler {
        handle(&handler, link);
    }
}

#[cfg(test)]
mod tests {
    use aratu_scene::Scene;

    use super::*;
    use crate::host::flush;
    use crate::{Signal, column, mount, show, signal};

    fn note(seen: Signal<Vec<String>>, by: &'static str) -> impl FnMut(&str) + 'static {
        move |link| seen.update(|seen| seen.push(format!("{by} {link}")))
    }

    #[test]
    fn links_go_to_the_last_one_mounted_and_wait_for_the_first() {
        let mut scene = Scene::new();
        let (seen, inside) = (signal(Vec::new()), signal(false));
        open("mail:1");
        let root = || {
            on_link(note(seen, "app"));
            column().child(show(
                move || inside.get(),
                move || {
                    on_link(note(seen, "sheet"));
                    column()
                },
            ))
        };
        mount(&mut scene, root(), 100.0, 100.0, 1.0);
        assert_eq!(seen.get(), ["app mail:1"], "the one it started for");

        inside.set(true);
        flush::flush(&mut scene, 100.0, 100.0, 1.0);
        open("mail:2");
        inside.set(false);
        flush::flush(&mut scene, 100.0, 100.0, 1.0);
        open("mail:2");
        assert_eq!(seen.get()[1..], ["sheet mail:2", "app mail:2"]);
    }
}
