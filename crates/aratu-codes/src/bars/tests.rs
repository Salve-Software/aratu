use super::*;

const SAID: [(CodeKind, &str); 9] = [
    (CodeKind::Ean13, "7891000100103"),
    (CodeKind::Ean13, "0012345678905"),
    (CodeKind::Ean13, "9780306406157"),
    (CodeKind::Ean8, "96385074"),
    (CodeKind::Code128, "TIDE-7/40 pier #3"),
    (CodeKind::Code128, "00123456789012345675"),
    (CodeKind::Code128, "BR12345678901X"),
    (CodeKind::Itf, "14012345678905"),
    (
        CodeKind::Itf,
        "00193373700000001000500940144816060680935031",
    ),
];

fn printed(kind: CodeKind, text: &str, module: f32, ink: f32) -> Vec<f32> {
    let bars = bars(kind, text).expect("what the kind can say");
    let mut widths = vec![10.0 * module];
    for run in bars.chunk_by(|one, other| one == other) {
        let ink = if run[0] { ink } else { -ink };
        widths.push(run.len() as f32 * module + ink);
    }
    widths.push(10.0 * module);
    widths
}

fn read_widths(widths: &[f32]) -> Vec<Code> {
    let all = [
        CodeKind::Ean13,
        CodeKind::Ean8,
        CodeKind::Code128,
        CodeKind::Itf,
    ];
    scan_line::codes_in(widths, &all)
}

#[test]
fn what_is_written_is_read_from_both_ends() {
    for (kind, text) in SAID {
        let code = [Code {
            kind,
            text: text.to_owned(),
        }];
        let widths = printed(kind, text, 3.0, 0.0);
        let turned: Vec<f32> = widths.iter().rev().copied().collect();
        assert_eq!(read_widths(&widths), code);
        assert_eq!(read_widths(&turned), code);
    }
}

#[test]
fn ink_may_run_or_be_short() {
    for ink in [-0.9, -0.5, 0.5, 0.9] {
        for (kind, text) in SAID {
            let codes = read_widths(&printed(kind, text, 3.0, ink));
            assert!(
                codes.len() == 1 && codes[0].text == text,
                "{kind:?} with {ink}: {codes:?}"
            );
        }
    }
}

#[test]
fn each_symbol_of_code_128_has_bars_of_its_own() {
    let mut seen = Vec::new();
    for symbol in code128::SYMBOLS {
        let bars = symbol[0] + symbol[2] + symbol[4];
        assert!(symbol.iter().sum::<u8>() == 11 && bars.is_multiple_of(2));
        assert!(!seen.contains(&symbol));
        seen.push(symbol);
    }
}

#[test]
fn a_kind_says_only_what_it_can() {
    assert_eq!(
        bars(CodeKind::Ean13, "789100010010"),
        bars(CodeKind::Ean13, "7891000100103")
    );
    assert_eq!(bars(CodeKind::Ean13, "7891000100104"), None);
    assert_eq!(bars(CodeKind::Ean8, "9638507x"), None);
    assert_eq!(bars(CodeKind::Itf, "123"), None);
    assert_eq!(bars(CodeKind::Code128, "maré"), None);
    assert_eq!(bars(CodeKind::Qr, "tide"), None);
}

#[test]
fn random_bars_are_seldom_taken_for_a_code() {
    let mut chance = crate::tests::Chance::new(7);
    let mut taken = 0;
    for _ in 0..200_000 {
        let mut widths = vec![40.0];
        for _ in 0..19 + 2 * chance.below(26) {
            widths.push(3.0 * (1 + chance.below(3)) as f32 + chance.between(-0.6, 0.6));
        }
        widths.push(40.0);
        taken += read_widths(&widths).len();
    }
    assert!(taken < 5, "{taken} of 200,000, and two lines have to agree");
}
