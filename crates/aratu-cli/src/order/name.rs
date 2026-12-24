//! The names of functions, the same in every app that has them.

use addr2line::demangle_auto;

const ANY: &str = "<*>";

pub(super) fn readable(symbol: &str) -> String {
    let (name, copy) = symbol.rsplit_once('.').unwrap_or((symbol, ""));
    let is_copy = !copy.is_empty() && copy.bytes().all(|byte| byte.is_ascii_digit());
    demangle_auto(if is_copy { name } else { symbol }.into(), None).into_owned()
}

fn is_in_a_word(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || byte == b'_'
}

// A path starts with the name of its crate.
pub(super) fn crates_in(name: &str) -> impl Iterator<Item = &str> {
    let mut left = name;
    let mut is_inside_a_path = false;
    std::iter::from_fn(move || {
        while let Some(first) = left.bytes().next() {
            if !is_in_a_word(first) {
                is_inside_a_path = left.starts_with("::") || (is_inside_a_path && first == b':');
                left = left.split_at(left.chars().next()?.len_utf8()).1;
                continue;
            }
            let end = left.bytes().position(|byte| !is_in_a_word(byte));
            let (word, rest) = left.split_at(end.unwrap_or(left.len()));
            left = rest;
            let starts_a_path = !is_inside_a_path && rest.starts_with("::");
            is_inside_a_path = false;
            if starts_a_path {
                return Some(word);
            }
        }
        None
    })
}

fn end_of_types(name: &str) -> usize {
    let mut depth = 0;
    let mut before = b' ';
    for (at, byte) in name.bytes().enumerate() {
        match byte {
            b'<' => depth += 1,
            b'>' if before != b'-' => depth -= 1,
            _ => {}
        }
        if depth == 0 {
            return at + 1;
        }
        before = byte;
    }
    name.len()
}

// A list of rows has the type of the row in its name, which no other app has.
pub(super) fn with_any_type_of_an_app(name: &str, is_of_app: impl Fn(&str) -> bool) -> String {
    let mut written = String::with_capacity(name.len());
    let mut left = name;
    while let Some(at) = left.find('<') {
        let (before, types) = left.split_at(at);
        written.push_str(before);
        let follows_a_name =
            written.ends_with("::") || written.ends_with(|c: char| c.is_alphanumeric() || c == '_');
        let (types, rest) = types.split_at(end_of_types(types));
        if follows_a_name && crates_in(types).any(&is_of_app) {
            written.push_str(ANY);
            left = rest;
        } else {
            written.push('<');
            left = &left[at + 1..];
        }
    }
    written + left
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_of_mail(name: &str) -> bool {
        name == "mail"
    }

    #[test]
    fn a_name_starts_each_of_its_paths_with_a_crate() {
        let name = "<aratu_ui::list::List<mail::Row> as core::ops::Drop>::drop::{closure#0}";
        assert_eq!(
            crates_in(name).collect::<Vec<_>>(),
            ["aratu_ui", "mail", "core"]
        );
        assert_eq!(crates_in("<str>::len").count(), 0);
        assert_eq!(crates_in("__aarch64_ldadd4_relax").count(), 0);
    }

    #[test]
    fn a_function_over_a_type_of_an_app_is_the_same_in_every_app() {
        for (name, same) in [
            (
                "aratu_ui::list::rows::<u32, mail::Row>::{closure#1}",
                "aratu_ui::list::rows::<*>::{closure#1}",
            ),
            (
                "<aratu_ui::App<alloc::vec::Vec<mail::Row>> as aratu_shell::App>::frame",
                "<aratu_ui::App<*> as aratu_shell::App>::frame",
            ),
            (
                "aratu_ui::text::<fn(u32) -> mail::Row>",
                "aratu_ui::text::<*>",
            ),
            (
                "<alloc::vec::Vec<aratu_ui::Element>>::push",
                "<alloc::vec::Vec<aratu_ui::Element>>::push",
            ),
        ] {
            assert_eq!(with_any_type_of_an_app(name, is_of_mail), same);
        }
    }

    #[test]
    fn a_function_of_an_app_stays_one_of_an_app() {
        for name in ["mail::run", "<mail::Row as aratu_ui::View>::build"] {
            let same = with_any_type_of_an_app(name, is_of_mail);
            assert!(crates_in(&same).any(is_of_mail), "{same}");
        }
    }

    #[test]
    fn a_copy_that_the_compiler_made_has_the_name_of_the_function() {
        let symbol = "_RNvNtCs6YvSDYEE77W_3std4time3now";
        assert_eq!(readable(symbol), "std::time::now");
        assert_eq!(readable(&format!("{symbol}.3432")), "std::time::now");
        assert_eq!(readable("__aarch64_ldadd4_relax"), "__aarch64_ldadd4_relax");
    }
}
