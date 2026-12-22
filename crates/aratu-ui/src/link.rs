//! Links the system opens the app with: the one it starts for, and the ones that come later.

use std::cell::RefCell;
use std::rc::Rc;

use aratu_reactive::{on_cleanup, untrack};

type Handler = Rc<RefCell<dyn FnMut(&str)>>;

/// Who takes the links, the last one mounted at the end, and the links that came before anyone.
#[derive(Default)]
struct Links {
    next: u64,
    handlers: Vec<(u64, Handler)>,
    waiting: Vec<String>,
}

thread_local! {
    static LINKS: RefCell<Links> = RefCell::default();
}

/// While it is mounted, `handler` takes the links the app is opened with; the last mounted wins.
pub fn on_link(handler: impl FnMut(&str) + 'static) {
    let handler: Handler = Rc::new(RefCell::new(handler));
    let (id, waiting) = LINKS.with_borrow_mut(|links| {
        links.next += 1;
        links.handlers.push((links.next, Rc::clone(&handler)));
        (links.next, std::mem::take(&mut links.waiting))
    });
    on_cleanup(move || LINKS.with_borrow_mut(|links| links.handlers.retain(|(at, _)| *at != id)));
    for link in waiting {
        take(&handler, &link);
    }
}

fn take(handler: &Handler, link: &str) {
    untrack(|| (handler.borrow_mut())(link));
}

/// Gives a link to who takes them, or keeps it until someone does.
pub(crate) fn open(link: &str) {
    let handler = LINKS.with_borrow_mut(|links| {
        let handler = links.handlers.last().map(|(_, handler)| Rc::clone(handler));
        if handler.is_none() {
            links.waiting.push(link.to_owned());
        }
        handler
    });
    if let Some(handler) = handler {
        take(&handler, link);
    }
}

#[cfg(test)]
mod tests {
    use aratu_scene::Scene;

    use super::*;
    use crate::host::placing;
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
        placing::flush(&mut scene, 100.0, 100.0, 1.0);
        open("mail:2");
        inside.set(false);
        placing::flush(&mut scene, 100.0, 100.0, 1.0);
        open("mail:2");
        assert_eq!(seen.get()[1..], ["sheet mail:2", "app mail:2"]);
    }
}
