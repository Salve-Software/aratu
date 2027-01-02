//! Which crate a part of a build is of, as its name tells it.

use super::atoms::{Atom, Atoms, Kind};

// Such a name begins with where it is, and that with its crate: `Cs`, a number, the length of the name and the name.
fn crate_in(name: &str) -> Option<&str> {
    let starts = name.match_indices("Cs");
    let mut found = starts.filter_map(|(at, start)| {
        let (_, own) = name[at + start.len()..].split_once('_')?;
        let digits = own.find(|letter: char| !letter.is_ascii_digit())?;
        let (length, own) = own.split_at(digits);
        let own = own.strip_prefix('_').unwrap_or(own);
        own.get(..length.parse().ok()?)
    });
    found.next()
}

impl Atom<'_> {
    pub(super) fn is_variable_of(&self, crates: &[&str]) -> bool {
        let is_variable = !matches!(self.kind, Kind::Code | Kind::Constant);
        let own = self.name().filter(|_| is_variable).and_then(crate_in);
        own.is_some_and(|own| crates.contains(&own))
    }

    // On Linux each thread has room for what the program has, and no more. What is in a section of its own is found by
    // the place that a linker gave it.
    pub(super) fn can_be_anew(&self) -> bool {
        const USUAL: [&str; 6] = [".data", ".bss", "__data", "__bss", "__common", "__thread_"];
        let is_of_thread = self.kind == Kind::StartOfThread;
        !is_of_thread && USUAL.iter().any(|start| self.section.starts_with(start))
    }
}

impl Atoms<'_> {
    pub(super) fn have_names_with_crates(&self, own: &[&str]) -> bool {
        let mut crates = self.named.keys().filter_map(|name| crate_in(name));
        own.is_empty() || crates.any(|one| own.contains(&one))
    }
}

#[cfg(test)]
mod tests {
    use super::crate_in;

    #[test]
    fn a_name_tells_its_crate() {
        for (name, own) in [
            (
                "_RNvCsegSLb2rSwAA_11ndk_context15ANDROID_CONTEXT.0",
                Some("ndk_context"),
            ),
            ("__RNvNtCsajwJMMjTUbK_4tide5store5ITEMS", Some("tide")),
            (
                "_RNvNCNvMs1Cs_NtCs23EpA4PzLxe_3jni10exceptions3get05CLASS",
                Some("jni"),
            ),
            ("_ARATU_BEGAN", None),
            ("Cs", None),
        ] {
            assert_eq!(crate_in(name), own, "{name}");
        }
    }
}
