use read_fonts::types::Tag;

use super::{GlyphSet, RuleKind, Table, TableKind};

const AT: u16 = 0xfffe;
const NOTHING: u16 = 0;
const NO_FEATURE: u16 = super::NO_FEATURE;

// Puts tables after the numbers of one, and where each is in place of an `AT`.
fn join(numbers: &[u16], tables: &[Vec<u16>]) -> Vec<u16> {
    let (mut all, mut next) = (numbers.to_vec(), numbers.len());
    let holes = all.iter_mut().filter(|number| **number == AT);
    for (hole, table) in holes.zip(tables) {
        *hole = 2 * next as u16;
        next += table.len();
    }
    all.into_iter()
        .chain(tables.iter().flatten().copied())
        .collect()
}

fn bytes(numbers: &[u16]) -> Vec<u8> {
    numbers
        .iter()
        .flat_map(|number| number.to_be_bytes())
        .collect()
}

fn set(glyphs: &[u16]) -> GlyphSet {
    GlyphSet::default().with(glyphs)
}

fn covering(glyphs: &[u16]) -> Vec<u16> {
    [&[1, glyphs.len() as u16], glyphs].concat()
}

fn applies_to(numbers: &[u16], is_chained: bool, texts: &[&[u16]]) -> Vec<bool> {
    let bytes = bytes(numbers);
    let texts = texts.iter();
    let applies = texts.map(|glyphs| Table(&bytes).context_may_apply(is_chained, &set(glyphs)));
    applies
        .map(|applies| applies.expect("a whole table"))
        .collect()
}

#[test]
fn a_set_has_the_glyphs_that_were_put_in_it() {
    let (small, large) = (set(&[3, 64]), set(&[3, 64]).with(&[9_000]));
    assert!(small.has(3) && small.has(64) && !small.has(9_000) && !small.has(4));
    assert!(large.has(3) && large.has(9_000) && !large.has(9_001));
}

#[test]
fn a_table_covers_glyphs_one_by_one_or_in_ranges() {
    let ranges = bytes(&[2, 2, 5, 7, 0, 20, 20, 3]);
    assert_eq!(Table(&ranges).covered(), Some(vec![5, 6, 7, 20]));
    let each = bytes(&covering(&[4, 9]));
    assert_eq!(Table(&each).covered(), Some(vec![4, 9]));
    assert_eq!(Table(&bytes(&[3, 0])).covered(), None, "of another format");
}

#[test]
fn a_rule_about_glyphs_needs_all_of_them() {
    let of_five = join(&[1, AT], &[vec![3, 0, 7, 8]]);
    let of_six = join(&[1, AT], &[vec![2, 0, 7]]);
    let rule = join(
        &[1, AT, 3, AT, NOTHING, AT],
        &[covering(&[5, 9, 6]), of_five, of_six],
    );
    let texts: [&[u16]; 6] = [&[5, 7, 8], &[5, 7], &[7, 8], &[6, 7], &[9, 7, 8], &[6]];
    assert_eq!(
        applies_to(&rule, false, &texts),
        [true, false, false, true, false, false]
    );
}

#[test]
fn a_rule_about_classes_needs_a_glyph_of_each() {
    let classes = vec![2, 2, 10, 19, 1, 30, 39, 2];
    let after_the_first = join(&[1, AT], &[vec![2, 0, 2]]);
    let sets = [
        covering(&[10, 11]),
        classes.clone(),
        after_the_first.clone(),
    ];
    let plain = join(&[2, AT, AT, 2, NOTHING, AT], &sets);
    let texts: [&[u16]; 4] = [&[10, 30], &[10, 11], &[12, 30], &[11, 35, 50]];
    assert_eq!(
        applies_to(&plain, false, &texts),
        [true, false, false, true]
    );

    let around = join(&[1, AT], &[vec![1, 1, 1, 1, 3]]);
    let after = vec![1, 60, 2, 3, 0];
    let sets = [covering(&[10]), classes.clone(), classes, after, around];
    let chained = join(&[2, AT, AT, AT, AT, 2, NOTHING, AT], &sets);
    let texts: [&[u16]; 4] = [&[10, 60], &[10, 61], &[11, 60], &[10, 11, 12]];
    assert_eq!(
        applies_to(&chained, true, &texts),
        [true, false, false, false]
    );
}

#[test]
fn a_glyph_that_no_class_names_is_of_the_first_one() {
    let classes = vec![2, 1, 10, 19, 1];
    let then_another = join(&[1, AT], &[vec![2, 0, 0]]);
    let sets = [covering(&[10]), classes, then_another];
    let rule = join(&[2, AT, AT, 2, NOTHING, AT], &sets);
    assert_eq!(applies_to(&rule, false, &[&[10, 50], &[50]]), [true, false]);
}

#[test]
fn a_rule_with_sets_of_glyphs_needs_one_of_each() {
    let sets = [&[1, 2], &[5, 6], &[8, 9]].map(|glyphs| covering(glyphs));
    let chained = join(&[3, 1, AT, 1, AT, 1, AT, 0], &sets);
    let texts: [&[u16]; 4] = [&[1, 6, 8], &[1, 6], &[6, 8], &[2, 5, 9, 70]];
    assert_eq!(
        applies_to(&chained, true, &texts),
        [true, false, false, true]
    );
    let plain = join(&[3, 2, 0, AT, AT], &sets[..2]);
    assert_eq!(applies_to(&plain, false, &texts), [true, true, false, true]);
}

// Three scripts: one with `kern`, and `locl` for a language of its own, one that requires `odd `, and
// one that has only languages.
fn substitutions(lookups: &[Vec<u16>]) -> Vec<u16> {
    let tag = |name: &[u8; 4]| [[name[0], name[1]], [name[2], name[3]]].map(u16::from_be_bytes);
    let ([k, n], [l, c], [o, d]) = (tag(b"kern"), tag(b"locl"), tag(b"odd "));
    let [language, more] = tag(b"TRK ");
    let own = vec![0, NO_FEATURE, 1, 0];
    let of_language = vec![0, NO_FEATURE, 1, 1];
    let latin = join(&[AT, 1, language, more, AT], &[own, of_language]);
    let other = join(&[AT, 0], &[vec![0, 2, 0]]);
    let languages_only = vec![0, 0];
    let scripts = [latin, other, languages_only];
    let scripts = join(&[3, k, n, AT, l, c, AT, o, d, AT], &scripts);
    let feature = |lookup: u16| vec![0, 1, lookup];
    let features = [feature(0), feature(1), feature(2)];
    let features = join(&[3, k, n, AT, l, c, AT, o, d, AT], &features);
    let holes = vec![AT; lookups.len()];
    let lookups = join(&[&[lookups.len() as u16], &holes[..]].concat(), lookups);
    let changes = join(&[1, 0, 1, 0, 0, AT], &[feature(3)]);
    let variations = join(&[1, 0, 0, 1, 0, 0, 0, AT], &[changes]);
    join(
        &[1, 1, AT, AT, AT, 0, AT],
        &[scripts, features, lookups, variations],
    )
}

#[test]
fn a_table_tells_the_lookups_that_are_on_by_default() {
    let single = |glyph: u16| join(&[1, 0, 1, AT], &[join(&[1, AT, 1], &[covering(&[glyph])])]);
    let extended = join(&[1, 1, 0, AT], &[join(&[1, AT, 1], &[covering(&[13])])]);
    let extended = join(&[7, 0, 1, AT], &[extended]);
    let table = bytes(&substitutions(&[
        single(10),
        single(11),
        single(12),
        extended,
    ]));
    let touched_with = |is_on: fn(Tag) -> bool| -> Vec<u16> {
        let lookups = Table(&table).lookups(TableKind::Substitutions, is_on);
        let lookups = lookups.expect("a whole table");
        let touch = |glyph: &u16| {
            let mut lookups = lookups.iter();
            lookups.any(|lookup| lookup.may_touch(&set(&[*glyph])))
        };
        (10..14).filter(touch).collect()
    };
    assert_eq!(
        touched_with(|_| true),
        [10, 12, 13],
        "none of another language"
    );
    assert_eq!(touched_with(|_| false), [12], "what is required");
}

#[test]
fn a_table_of_a_newer_kind_tells_nothing() {
    let single = join(&[1, 0, 1, AT], &[join(&[1, AT, 1], &[covering(&[7])])]);
    let table = substitutions(&[single.clone(), single.clone(), single.clone(), single]);
    let is_read = |table: &[u16]| {
        let table = bytes(table);
        let lookups = Table(&table).lookups(TableKind::Substitutions, |_| true);
        lookups.is_some()
    };
    let minor_of_variations = usize::from(table[6]) / 2 + 1;
    for (at, version) in [(0, 2), (1, 2), (minor_of_variations, 1)] {
        let mut newer = table.clone();
        newer[at] = version;
        assert!(is_read(&table) && !is_read(&newer), "{version} at {at}");
    }
}

#[test]
fn ligatures_are_known_by_their_first_two_glyphs() {
    let of_five = join(&[2, AT, AT], &[vec![90, 3, 6, 7], vec![91, 2, 8]]);
    let subtable = join(&[1, AT, 2, NOTHING, AT], &[covering(&[4, 5]), of_five]);
    let lookup = |flag: u16| bytes(&join(&[4, flag, 1, AT], std::slice::from_ref(&subtable)));
    let marks_are_ignored = lookup(8);
    let ligatures = Table(&marks_are_ignored).lookup(TableKind::Substitutions);
    let ligatures = ligatures.expect("a whole table");
    assert!(ligatures.kind == RuleKind::Ligature);
    assert_eq!(ligatures.starts_of_ligatures(), Some(vec![[5, 6], [5, 8]]));
    let bases_are_ignored = lookup(2);
    let ligatures = Table(&bases_are_ignored).lookup(TableKind::Substitutions);
    assert!(ligatures.is_some_and(|ligatures| ligatures.kind == RuleKind::Other));
}

#[test]
fn a_ligature_of_one_glyph_changes_it_wherever_it_is() {
    let of_five = join(&[1, AT], &[vec![90, 1]]);
    let subtable = join(&[1, AT, 1, AT], &[covering(&[5]), of_five]);
    let mut lookup = bytes(&join(&[4, 0, 1, AT], &[subtable]));
    lookup.extend([0; 4]);
    let lookup = Table(&lookup).lookup(TableKind::Substitutions);
    assert_eq!(lookup.and_then(|lookup| lookup.starts_of_ligatures()), None);
}

#[test]
fn a_rule_that_cannot_be_read_may_touch_anything() {
    let of_another_format = vec![9, 0];
    let lookup = bytes(&join(
        &[1, 0, 1, AT],
        &[join(&[1, AT, 1], &[of_another_format])],
    ));
    let lookup = Table(&lookup).lookup(TableKind::Substitutions);
    assert!(lookup.is_some_and(|lookup| lookup.may_touch(&set(&[7]))));
}

#[test]
fn a_pair_is_known_if_only_its_first_glyph_moves() {
    let moves_first = |format: u16, flag: u16, second: u16| {
        let pairs = join(&[format, AT, 4, second, 0], &[covering(&[5])]);
        let lookup = bytes(&join(&[2, flag, 1, AT], &[pairs]));
        let lookup = Table(&lookup).lookup(TableKind::Positions);
        lookup.and_then(|lookup| lookup.moves_first_of_neighbors())
    };
    assert_eq!(moves_first(1, 8, 0), Some(true));
    assert_eq!(moves_first(3, 8, 0), Some(false), "of another format");
    assert_eq!(moves_first(1, 8, 4), Some(false), "the second one moves");
    assert_eq!(moves_first(1, 4, 0), Some(false), "with others between");
}

#[test]
fn a_table_that_ends_too_soon_tells_nothing() {
    let sets = [&[1, 2], &[5, 6], &[8, 9]].map(|glyphs| covering(glyphs));
    let chained = bytes(&join(&[3, 1, AT, 1, AT, 1, AT, 0], &sets));
    let whole = set(&[1, 5, 8]);
    for end in 0..chained.len() {
        let cut = Table(&chained[..end]).context_may_apply(true, &whole);
        assert_eq!(cut, None, "{end} of {} bytes", chained.len());
    }
    let single = join(&[1, 0, 1, AT], &[join(&[1, AT, 1], &[covering(&[7])])]);
    let table = bytes(&substitutions(&[
        single.clone(),
        single.clone(),
        single.clone(),
        single,
    ]));
    for end in 0..table.len() {
        let lookups = Table(&table[..end]).lookups(TableKind::Substitutions, |_| true);
        let mut lookups = lookups.into_iter().flatten();
        assert!(lookups.all(|lookup| lookup.may_touch(&set(&[7]))), "{end}");
    }
}
