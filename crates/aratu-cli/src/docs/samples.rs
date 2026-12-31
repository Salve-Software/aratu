//! Code to begin from: the screens of `examples/samples`, and the controls of the gallery.

#[derive(Clone, Copy)]
pub(super) struct Sample {
    pub(super) name: &'static str,
    pub(super) code: &'static str,
}

macro_rules! samples_in {
    ($folder:literal: $($name:literal)*) => {
        &[$(Sample {
            name: $name,
            code: include_str!(concat!("../../../../examples/", $folder, "/", $name, ".rs")),
        }),*]
    };
}

pub(super) const SCREENS: &[Sample] = samples_in!(
    "samples/src/samples":
    "rows" "form" "trip" "server" "chat" "search" "logbook" "cards" "questions" "shared" "chart"
    "ink" "poster" "stars" "wall" "episode" "clips" "films" "header" "diary" "club" "receipt"
    "places" "spending" "sleep" "weather" "comments" "sign_in" "phone_number"
    "crossing" "board" "album"
);

pub(super) const CONTROLS: &[Sample] = samples_in!(
    "components/src/samples":
    "avatar" "badge" "button" "calendar" "calendar_view" "card" "checkbox" "context_menu" "dialog"
    "disabled" "empty_state" "floating" "icon" "icon_button" "list_row" "looks" "masked_field" "menu"
    "nav_bar" "number_field" "paste_button" "progress_bar" "radio_group" "refreshable" "reorder"
    "search_field" "segmented" "sheet" "slider" "spinner" "stepper" "stops" "swipe" "switch"
    "tab_view" "text" "text_field" "theme" "time_picker" "toast" "wheel"
);

const TESTS: [Sample; 2] = [
    Sample {
        name: "rows_test",
        code: include_str!("../../../../examples/samples/src/tests/rows.rs"),
    },
    Sample {
        name: "chat_test",
        code: include_str!("../../../../examples/samples/src/tests/chat.rs"),
    },
];

const SHARED_BY_TESTS: Sample = Sample {
    name: "opened",
    code: include_str!("../../../../examples/samples/src/tests/opened.rs"),
};

pub(super) fn all() -> impl Iterator<Item = Sample> {
    let screens = SCREENS.iter().chain(CONTROLS).copied();
    screens.chain(TESTS)
}

impl Sample {
    pub(super) fn about(self) -> String {
        let lines = self.code.lines();
        let lines = lines.map_while(|line| line.strip_prefix("//! "));
        lines.collect::<Vec<_>>().join(" ")
    }

    pub(super) fn text(self) -> String {
        let own = format!("// {}.rs\n\n{}\n", self.name, self.code.trim_end());
        let is_test = TESTS.iter().any(|test| test.name == self.name);
        if is_test {
            format!("{own}\n{}", SHARED_BY_TESTS.text())
        } else {
            own
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use super::*;

    #[test]
    fn every_sample_can_be_printed() {
        let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        for (folder, printed) in [
            ("samples/src/samples", SCREENS),
            ("components/src/samples", CONTROLS),
        ] {
            let files = fs::read_dir(examples.join(folder)).expect("the samples");
            let names = files.map(|file| {
                let path = file.expect("a file").path();
                let name = path.file_stem().expect("a name");
                name.to_string_lossy().into_owned()
            });
            let mut names: Vec<_> = names.collect();
            let mut printed: Vec<_> = printed.iter().map(|sample| sample.name).collect();
            names.sort_unstable();
            printed.sort_unstable();
            assert_eq!(printed, names);
        }
    }

    #[test]
    fn a_test_comes_with_what_all_of_them_share() {
        for test in TESTS {
            assert!(
                test.text().contains("fn in_light_and_dark("),
                "{}",
                test.name
            );
        }
    }

    #[test]
    fn a_screen_says_what_it_is() {
        for sample in SCREENS {
            let about = sample.about();
            assert!((20..200).contains(&about.len()), "{}: {about}", sample.name);
        }
    }
}
