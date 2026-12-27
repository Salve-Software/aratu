//! Which forms each language has for what is counted, by the plural rules of the Unicode CLDR for
//! whole numbers. The rules themselves are functions of `aratu-ui`, by the names here.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    OneNumber,
    Several,
    Millions,
    Fractions,
}

#[derive(Debug)]
pub(crate) struct Form {
    pub(crate) name: &'static str,
    pub(crate) numbers: &'static str,
    pub(crate) kind: Kind,
}

#[derive(Debug)]
pub(crate) struct Rule {
    languages: &'static str,
    pub(crate) function: &'static str,
    pub(crate) forms: &'static [Form],
}

pub(crate) const NAMES: [&str; 6] = ["zero", "one", "two", "few", "many", "other"];

const fn single(name: &'static str, numbers: &'static str) -> Form {
    let kind = Kind::OneNumber;
    Form {
        name,
        numbers,
        kind,
    }
}

const fn several(name: &'static str, numbers: &'static str) -> Form {
    let kind = Kind::Several;
    Form {
        name,
        numbers,
        kind,
    }
}

const fn fractions(name: &'static str) -> Form {
    let kind = Kind::Fractions;
    let numbers = "1.5";
    Form {
        name,
        numbers,
        kind,
    }
}

const MILLIONS: Form = Form {
    name: "many",
    numbers: "1000000, 2000000",
    kind: Kind::Millions,
};
const REST: Form = several("other", "all other numbers");

const OTHERS: Rule = Rule {
    languages: "",
    function: "english",
    forms: &[
        Form {
            kind: Kind::Millions,
            ..single("one", "1")
        },
        REST,
    ],
};

const RULES: [Rule; 27] = [
    Rule {
        languages: "bm bo dz hnj id ig ii in ja jbo jv jw kde kea km ko lkt lo ms my nqo osa sah ses \
                    sg su th to tpi vi wo yo yue zh",
        function: "japanese",
        forms: &[several("other", "any number")],
    },
    Rule {
        languages: "af an asa ast az bal bem bez bg brx ce cgg chr ckb da de dv ee el en eo et eu fi \
                    fo fur fy gl gsw ha haw hu ia io jgo ji jmc ka kaj kcg kk kkj kl ks ksb ku ky lb \
                    lg lij mas mgo ml mn mr nah nb nd ne nl nn nnh no nr ny nyn om or os pap ps rm \
                    rof rwk saq sc sd sdh seh sn so sq ss ssy st sv sw syr ta te teo tig tk tn tr ts \
                    ug ur uz ve vo vun wae xh xog yi",
        function: "english",
        forms: &[single("one", "1"), REST],
    },
    Rule {
        languages: "ca es it lld pt-PT scn vec",
        function: "spanish",
        forms: &[single("one", "1"), MILLIONS, REST],
    },
    Rule {
        languages: "fr pt",
        function: "french",
        forms: &[several("one", "0 and 1"), MILLIONS, REST],
    },
    Rule {
        languages: "ak am as bho bn csw doi fa ff gu guw hi hy kab kn ln mg nso pa pcm si ti wa zu",
        function: "hindi",
        forms: &[several("one", "0 and 1"), REST],
    },
    Rule {
        languages: "be ru uk",
        function: "russian",
        forms: &[
            several("one", "1, 21, 31, 101"),
            several("few", "2, 3, 4, 22"),
            several("many", "0, 5, 11, 20"),
            fractions("other"),
        ],
    },
    Rule {
        languages: "pl",
        function: "polish",
        forms: &[
            single("one", "1"),
            several("few", "2, 3, 4, 22"),
            several("many", "0, 5, 11, 21"),
            fractions("other"),
        ],
    },
    Rule {
        languages: "cs sk",
        function: "czech",
        forms: &[
            single("one", "1"),
            several("few", "2, 3 and 4"),
            fractions("many"),
            several("other", "0, 5, 22"),
        ],
    },
    Rule {
        languages: "bs hr sh sr",
        function: "serbian",
        forms: &[
            several("one", "1, 21, 31, 101"),
            several("few", "2, 3, 4, 22"),
            several("other", "0, 5, 11, 20"),
        ],
    },
    Rule {
        languages: "ar ars",
        function: "arabic",
        forms: &[
            single("zero", "0"),
            single("one", "1"),
            single("two", "2"),
            several("few", "3 to 10, 103"),
            several("many", "11 to 99, 111"),
            several("other", "100, 101, 102"),
        ],
    },
    Rule {
        languages: "he iu iw naq sat se sma smi smj smn sms",
        function: "hebrew",
        forms: &[single("one", "1"), single("two", "2"), REST],
    },
    Rule {
        languages: "is mk",
        function: "icelandic",
        forms: &[several("one", "1, 21, 31, 101"), REST],
    },
    Rule {
        languages: "lt",
        function: "lithuanian",
        forms: &[
            several("one", "1, 21, 31, 101"),
            several("few", "2 to 9, 22"),
            fractions("many"),
            several("other", "0, 10 to 20, 30"),
        ],
    },
    Rule {
        languages: "lv prg",
        function: "latvian",
        forms: &[
            several("zero", "0, 10 to 20, 30"),
            several("one", "1, 21, 31, 101"),
            REST,
        ],
    },
    Rule {
        languages: "mo ro",
        function: "romanian",
        forms: &[
            single("one", "1"),
            several("few", "0, 2 to 19, 101"),
            several("other", "20 to 100, 120"),
        ],
    },
    Rule {
        languages: "dsb hsb sl",
        function: "slovenian",
        forms: &[
            several("one", "1, 101, 201"),
            several("two", "2, 102, 202"),
            several("few", "3, 4, 103"),
            several("other", "0, 5, 100"),
        ],
    },
    Rule {
        languages: "ceb fil tl",
        function: "filipino",
        forms: &[
            several("one", "0 to 3, 5, 7, 8, 10"),
            several("other", "4, 6, 9, 14"),
        ],
    },
    Rule {
        languages: "blo ksh lag",
        function: "colognian",
        forms: &[single("zero", "0"), single("one", "1"), REST],
    },
    Rule {
        languages: "shi",
        function: "tachelhit",
        forms: &[several("one", "0 and 1"), several("few", "2 to 10"), REST],
    },
    Rule {
        languages: "tzm",
        function: "tamazight",
        forms: &[several("one", "0, 1, 11 to 99"), REST],
    },
    Rule {
        languages: "gd",
        function: "scottish_gaelic",
        forms: &[
            several("one", "1 and 11"),
            several("two", "2 and 12"),
            several("few", "3 to 10, 13 to 19"),
            REST,
        ],
    },
    Rule {
        languages: "ga",
        function: "irish",
        forms: &[
            single("one", "1"),
            single("two", "2"),
            several("few", "3 to 6"),
            several("many", "7 to 10"),
            REST,
        ],
    },
    Rule {
        languages: "br",
        function: "breton",
        forms: &[
            several("one", "1, 21, 31"),
            several("two", "2, 22, 32"),
            several("few", "3, 4, 9, 23"),
            MILLIONS,
            REST,
        ],
    },
    Rule {
        languages: "gv",
        function: "manx",
        forms: &[
            several("one", "1, 11, 21"),
            several("two", "2, 12, 22"),
            several("few", "0, 20, 40"),
            fractions("many"),
            REST,
        ],
    },
    Rule {
        languages: "kw",
        function: "cornish",
        forms: &[
            single("zero", "0"),
            single("one", "1"),
            several("two", "2, 22, 42"),
            several("few", "3, 23, 43"),
            several("many", "21, 41, 61"),
            REST,
        ],
    },
    Rule {
        languages: "mt",
        function: "maltese",
        forms: &[
            single("one", "1"),
            single("two", "2"),
            several("few", "0, 3 to 10"),
            several("many", "11 to 19, 111"),
            REST,
        ],
    },
    Rule {
        languages: "cy",
        function: "welsh",
        forms: &[
            single("zero", "0"),
            single("one", "1"),
            single("two", "2"),
            single("few", "3"),
            single("many", "6"),
            REST,
        ],
    },
];

// Where Portuguese is written as in Portugal.
const LIKE_PORTUGAL: [&str; 11] = [
    "AO", "CH", "CV", "FR", "GQ", "GW", "LU", "MO", "MZ", "ST", "TL",
];

impl Rule {
    pub(crate) fn of(tag: &str) -> &'static Self {
        let mut parts = tag.split('-');
        let language = parts.next().unwrap_or_default();
        let is_of_portugal = parts.any(|part| part == "PT" || LIKE_PORTUGAL.contains(&part));
        let language = match language {
            "pt" if is_of_portugal => "pt-PT",
            other => other,
        };
        let has_it = |rule: &&Self| rule.languages.split(' ').any(|own| own == language);
        RULES.iter().find(has_it).unwrap_or(&OTHERS)
    }

    pub(crate) fn has_one_form(&self) -> bool {
        self.forms.len() == 1
    }

    pub(crate) fn form(&self, name: &str) -> Option<&'static Form> {
        self.forms.iter().find(|form| form.name == name)
    }

    pub(crate) fn needed(&self) -> impl Iterator<Item = &'static Form> {
        let is_needed = |form: &&Form| matches!(form.kind, Kind::OneNumber | Kind::Several);
        self.forms.iter().filter(is_needed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_language_is_in_two_rules() {
        let all = RULES.iter().flat_map(|rule| rule.languages.split(' '));
        let mut all: Vec<_> = all.collect();
        let count = all.len();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), count);
        assert!(count > 180, "{count}");
        assert!(all.iter().all(|language| !language.is_empty()));
    }

    #[test]
    fn the_forms_are_in_their_order_and_end_with_the_others() {
        for rule in &RULES {
            let places = rule.forms.iter().map(|form| {
                let place = NAMES.iter().position(|name| *name == form.name);
                place.expect("a form of the CLDR")
            });
            let places: Vec<_> = places.collect();
            assert!(places.is_sorted(), "{}", rule.function);
            assert_eq!(places.last(), Some(&5), "{}", rule.function);
        }
    }

    #[test]
    fn a_region_counts_where_it_is_spoken_in_another_way() {
        let functions = [
            "pt",
            "pt-BR",
            "pt-PT",
            "pt-AO",
            "en-GB",
            "zh-Hant-TW",
            "tlh",
        ];
        let functions = functions.map(|tag| Rule::of(tag).function);
        let expected = [
            "french", "french", "spanish", "spanish", "english", "japanese", "english",
        ];
        assert_eq!(functions, expected);
    }
}
