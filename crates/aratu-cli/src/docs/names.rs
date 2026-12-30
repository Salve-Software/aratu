//! What the names of other kits lead to here, by the table of `docs/NAMES.md`.

use super::search::is_same;

const NAMES: &str = include_str!("../../../../docs/NAMES.md");

pub(super) struct Name {
    pub(super) own: &'static str,
    pub(super) told: String,
}

pub(super) fn leading_from(word: &str) -> Vec<Name> {
    let mut rows = rows();
    let kits = rows.next().unwrap_or_default();
    let found = rows.filter_map(|row| {
        let own = row.first()?.trim_matches('`');
        let note = row.last()?;
        let kits_with = kits.iter().zip(&row).filter_map(|(kit, names)| {
            let is_asked = |name: &str| name == word || is_same(name, word);
            let name = names.split(", ").find(|name| is_asked(name))?;
            Some((*kit, name))
        });
        let (kits, names): (Vec<_>, Vec<_>) = kits_with.filter(|(kit, _)| is_kit(kit)).unzip();
        let name = names.first().filter(|_| !is_same(own, word))?;
        let of_kits = format!("`{name}` of {}", kits.join(", "));
        let told = match own {
            "" => format!("{of_kits}: {note}"),
            own => format!("{of_kits} is `{own}` here. {note}"),
        };
        let told = told.trim_end().to_owned();
        Some(Name { own, told })
    });
    found.collect()
}

fn rows() -> impl Iterator<Item = Vec<&'static str>> {
    let lines = NAMES.lines().filter(|line| line.starts_with('|'));
    let rows = lines.filter(|line| !line.starts_with("| ---"));
    rows.map(|line| {
        let cells = line.trim_matches('|').split('|');
        cells.map(str::trim).collect()
    })
}

fn is_kit(column: &str) -> bool {
    !matches!(column, "Here" | "To know")
}

#[cfg(test)]
mod tests {
    use super::super::{search, topics};
    use super::*;

    fn told(word: &str) -> String {
        let names = leading_from(word).into_iter();
        names.map(|name| name.told + "\n").collect()
    }

    #[test]
    fn a_name_of_another_kit_leads_to_the_one_here() {
        assert_eq!(told("VStack"), "`VStack` of SwiftUI is `column` here.\n");
        for (word, start) in [
            (
                "AsyncImage",
                "`AsyncImage` of SwiftUI, Compose is `image` here.",
            ),
            (
                "KeyboardAvoidingView",
                "`KeyboardAvoidingView` of React Native is `page`",
            ),
            ("&&", "`&&` of React Native is `show` here."),
            ("LazyVGrid", "`LazyVGrid` of SwiftUI is `columns` here."),
            (
                "onChangeText",
                "`onChangeText` of React Native is `Signal` here.",
            ),
        ] {
            assert!(told(word).starts_with(start), "{}", told(word));
        }
        assert_eq!(told("text"), "", "it has the same name");
        assert_eq!(told("zzz"), "");
    }

    #[test]
    fn every_name_leads_to_one_that_is_there() {
        let topics = topics();
        assert!(rows().count() > 150);
        for row in rows().skip(1) {
            let [own, .., note] = &row[..] else {
                panic!("{row:?}")
            };
            assert_eq!(row.len(), 7, "{row:?}");
            let own = own.trim_matches('`');
            let is_there = !search::definitions(own, &topics).is_empty();
            assert!(is_there || own.is_empty() && !note.is_empty(), "{row:?}");
        }
    }
}
