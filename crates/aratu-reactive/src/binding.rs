//! A signal of a part of another value.

use std::rc::Rc;

use crate::{Signal, effect, signal, untrack};

/// A signal that follows what `read` returns, and hands what it is set to over to `write`: for a
/// field or a switch that changes a part of something, as the title of one book of a list.
pub fn binding<T: Clone + PartialEq + 'static>(
    read: impl Fn() -> T + 'static,
    write: impl Fn(T) + 'static,
) -> Signal<T> {
    let value = signal(untrack(&read));
    let read = Rc::new(read);
    let source = Rc::clone(&read);
    effect(move || {
        let now = source();
        value.maybe_update(|value| {
            let is_new = *value != now;
            *value = now;
            is_new
        });
    });
    effect(move || {
        let wanted = value.get();
        if untrack(&*read) != wanted {
            write(wanted);
        }
    });
    value
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::*;

    #[derive(Clone, PartialEq, Debug)]
    struct Book {
        title: String,
        page: u32,
    }

    fn book() -> Signal<Book> {
        signal(Book {
            title: "Dune".into(),
            page: 0,
        })
    }

    fn title_of(book: Signal<Book>) -> Signal<String> {
        let read = move || book.with(|book| book.title.clone());
        binding(read, move |title| book.update(|book| book.title = title))
    }

    #[test]
    fn a_binding_goes_both_ways() {
        let book = book();
        let title = title_of(book);
        title.set("Emma".into());
        assert_eq!(book.get().title, "Emma");
        book.update(|book| book.title = "Kindred".into());
        assert_eq!(title.get(), "Kindred");
        title.update(|title| title.push('!'));
        assert_eq!(book.get().title, "Kindred!");
    }

    #[test]
    fn only_what_is_new_goes_to_the_other_side() {
        let (book, writes) = (book(), Rc::new(Cell::new(0)));
        let count = Rc::clone(&writes);
        let page = binding(
            move || book.with(|book| book.page),
            move |page| {
                count.set(count.get() + 1);
                book.update(|book| book.page = page);
            },
        );
        let (shown, seen) = (Rc::new(Cell::new(0)), page);
        let shows = Rc::clone(&shown);
        effect(move || {
            seen.get();
            shows.set(shows.get() + 1);
        });
        assert_eq!((writes.get(), shown.get()), (0, 1), "as it is made");
        book.update(|book| book.title = "Emma".into());
        assert_eq!((writes.get(), shown.get()), (0, 1), "of another part");
        book.update(|book| book.page = 7);
        assert_eq!((writes.get(), shown.get()), (0, 2));
        page.set(8);
        page.set(8);
        assert_eq!((writes.get(), shown.get()), (1, 3));
    }

    #[test]
    fn what_is_written_otherwise_comes_back_as_it_is() {
        let page = signal(5);
        let typed = binding(
            move || page.get(),
            move |typed: i32| page.set(typed.min(340)),
        );
        typed.set(900);
        assert_eq!((page.get(), typed.get()), (340, 340));
    }

    #[test]
    fn what_is_not_written_stays_until_there_is_something_new() {
        let page = signal(5);
        let write = move |typed: String| drop(typed.parse().map(|typed| page.set(typed)));
        let typed = binding(move || page.get().to_string(), write);
        typed.set(String::new());
        assert_eq!((page.get(), &*typed.get()), (5, ""), "to type another");
        typed.set("7".into());
        assert_eq!(page.get(), 7);
        typed.set("seven".into());
        page.set(8);
        assert_eq!(typed.get(), "8");
    }
}
