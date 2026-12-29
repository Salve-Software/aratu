//! The class `R` of each SDK, by which its code finds its resources. An SDK has the names of them, and their numbers
//! are only known once all the resources of the app are linked.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write;

// As in `int string send`.
type Symbol<'a> = (&'a str, &'a str, &'a str);

fn symbols(listed: &str) -> impl Iterator<Item = (Symbol<'_>, &str)> {
    listed.lines().filter_map(|line| {
        let mut words = line.splitn(4, ' ');
        let symbol = (words.next()?, words.next()?, words.next()?);
        Some((symbol, words.next()?.trim()))
    })
}

pub(super) struct Numbers<'a>(BTreeMap<Symbol<'a>, &'a str>);

impl<'a> Numbers<'a> {
    pub(super) fn of_app(told_by_linker: &'a str) -> Self {
        Self(symbols(told_by_linker).collect())
    }

    // An SDK may list what only its maker had, of another one that did not come along.
    pub(super) fn class_of(&self, package: &str, listed_by_sdk: &str) -> String {
        let mut kinds: BTreeMap<&str, BTreeSet<Symbol<'_>>> = BTreeMap::new();
        for (symbol, _) in symbols(listed_by_sdk) {
            kinds.entry(symbol.1).or_default().insert(symbol);
        }
        let mut class = format!("package {package};\n\npublic final class R {{\n");
        for (kind, symbols) in kinds {
            let _ = writeln!(class, "    public static final class {kind} {{");
            let numbered = symbols
                .iter()
                .filter_map(|symbol| Some((symbol, self.0.get(symbol)?)));
            for ((of, _, name), number) in numbered {
                let _ = writeln!(class, "        public static final {of} {name} = {number};");
            }
            class.push_str("    }\n");
        }
        class + "}\n"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const OF_APP: &str = "\
        int attr size 0x7f010001\n\
        int[] styleable Button { 0x7f010001, 0x01010000 }\n\
        int styleable Button_size 0\n\
        int string send 0x7f020001\n\
        int string other 0x7f020002\n";

    #[test]
    fn an_sdk_gets_the_numbers_of_the_app_for_its_own_names() {
        let own = "int string send 0x0\nint styleable Button_size 0\nint[] styleable Button { 0x0, 0x0 }\nint attr size 0x0\n";
        let class = Numbers::of_app(OF_APP).class_of("com.example.push", own);
        assert!(class.starts_with("package com.example.push;\n\npublic final class R {\n"));
        for line in [
            "public static final int size = 0x7f010001;",
            "public static final int[] Button = { 0x7f010001, 0x01010000 };",
            "public static final int Button_size = 0;",
            "public static final int send = 0x7f020001;",
        ] {
            assert!(class.contains(line), "{line} in {class}");
        }
        assert!(!class.contains("other"));
    }

    #[test]
    fn a_resource_that_no_sdk_has_is_left_out() {
        let numbers = Numbers::of_app(OF_APP);
        let class = numbers.class_of(
            "com.example.push",
            "int drawable bell 0x0\nint string send 0x0",
        );
        assert!(
            class.contains("send = 0x7f020001;") && !class.contains("bell"),
            "{class}"
        );
    }
}
