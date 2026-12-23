use std::time::Instant;

use super::{STYLE, with_every_font};

const ROUNDS: usize = 15;
const WORDS: u32 = 2_000;

fn spell(alphabet: &str, mut number: u32) -> String {
    let letters: Vec<char> = alphabet.chars().collect();
    let count = letters.len() as u32;
    std::iter::repeat_with(|| {
        let letter = letters[(number % count) as usize];
        number = number / count + 7 * (number % count);
        letter
    })
    .take(7)
    .collect()
}

#[test]
#[ignore = "prints timings: cargo test --release -p aratu-text time_ -- --ignored --nocapture"]
fn time_words_not_seen_before() {
    let alphabets = [
        ("Latin", "etaoinshrdlcumwfgypbvk"),
        ("Arabic", "ابتثجحخدذرزسشصضطظعغفقكلمنهوي"),
        ("Hebrew", "אבגדהוזחטיכלמנסעפצקרשת"),
        ("Hindi", "कखगघचछजझटठडढतथदधनपफबभमयरलवशषसहािीुूेैोौ्"),
        ("Thai", "กขคงจชซญดตถทนบปผพฟมยรลวสหอาิีุูเแโ"),
    ];
    let mut system = with_every_font();
    let mut from = 0;
    for (script, alphabet) in alphabets {
        drop(system.paragraph(&spell(alphabet, 1), STYLE));
        let mut times: Vec<f64> = (0..ROUNDS)
            .map(|_| {
                let words: Vec<String> = (from..from + WORDS)
                    .map(|number| spell(alphabet, number))
                    .collect();
                from += WORDS;
                let start = Instant::now();
                for word in &words {
                    drop(system.paragraph(word, STYLE));
                }
                start.elapsed().as_secs_f64() * 1e6 / f64::from(WORDS)
            })
            .collect();
        times.sort_by(f64::total_cmp);
        println!("{script}: {:.2} µs a word", times[ROUNDS / 2]);
    }
}
