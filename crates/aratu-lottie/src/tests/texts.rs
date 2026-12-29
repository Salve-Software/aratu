//! Texts, with letters that are squares or those of the font of the app.

use super::{movie, picture_at};

const SQUARE_O_AND_NARROW_SPACE: &str = r#""fonts":{"list":[{"fName":"Buoy","fFamily":"Buoy","fStyle":"Regular","ascent":100}]},
"chars":[{"ch":"o","style":"Regular","fFamily":"Buoy","w":100,"data":{"shapes":[{"ty":"gr","it":[{"ty":"sh","ks":{"a":0,"k":
{"i":[[0,0],[0,0],[0,0],[0,0]],"o":[[0,0],[0,0],[0,0],[0,0]],"v":[[0,0],[100,0],[100,-100],[0,-100]],"c":true}}}]}]}},
{"ch":" ","style":"Regular","fFamily":"Buoy","w":50,"data":{}}]"#;

fn document(font: &str, text: &str, more: &str) -> String {
    format!(r#"{{"f":"{font}","s":2,"t":"{text}","lh":3,"fc":[1,0,0]{more}}}"#)
}

fn layer(documents: &[(u32, String)], at: [f32; 2]) -> String {
    let keys = documents.iter();
    let keys = keys.map(|(time, document)| format!(r#"{{"t":{time},"s":{document}}}"#));
    let keys: Vec<_> = keys.collect();
    format!(
        r#"{{"ty":5,"nm":"Sign","ip":0,"op":100,"ks":{{"p":{{"a":0,"k":{at:?}}}}},"t":{{"d":{{"k":[{}]}}}}}}"#,
        keys.join(",")
    )
}

fn rows(document: String, at: [f32; 2]) -> Vec<String> {
    let file = format!(
        r#"{SQUARE_O_AND_NARROW_SPACE},"layers":[{}]"#,
        layer(&[(0, document)], at)
    );
    let movie = movie([8, 6], &file);
    assert!(movie.not_drawn.is_empty(), "{:?}", movie.not_drawn);
    picture_at(movie, 0.0).rows()
}

#[test]
fn letters_of_the_file_stand_on_their_lines() {
    let two_lines = rows(document("Buoy", r"oo\ro", ""), [1.0, 2.0]);
    let expected = [
        ".RRRR...", ".RRRR...", "........", ".RR.....", ".RR.....", "........",
    ];
    assert_eq!(two_lines, expected);
    let in_the_middle = rows(document("Buoy", r"oo\ro", r#","j":2"#), [4.0, 2.0]);
    assert_eq!(in_the_middle[1], "..RRRR..");
    assert_eq!(in_the_middle[4], "...RR...");
    let to_the_right = rows(document("Buoy", "o o", r#","j":1"#), [8.0, 2.0]);
    assert_eq!(to_the_right[1], "...RR.RR");
    let apart = rows(document("Buoy", "oo", r#","tr":500"#), [0.0, 2.0]);
    assert_eq!(apart[1], "RR.RR...");
}

#[test]
fn a_text_in_a_box_wraps_between_words() {
    let in_a_box = document("Buoy", "o o o", r#","sz":[5,6],"ps":[1,0]"#);
    let rows = rows(in_a_box, [0.0, 0.0]);
    assert_eq!(rows[..2], [".RR.RR..", ".RR.RR.."]);
    assert_eq!(rows[3..5], [".RR.....", ".RR....."]);
}

#[test]
fn a_text_says_something_else_later() {
    let documents = [
        (0, document("Buoy", "o", "")),
        (10, document("Buoy", "ooo", "")),
    ];
    let file = format!(
        r#"{SQUARE_O_AND_NARROW_SPACE},"layers":[{}]"#,
        layer(&documents, [0.0, 2.0])
    );
    let row = |time| picture_at(movie([8, 6], &file), time).rows().remove(1);
    assert_eq!([row(5.0), row(15.0)], ["RR......", "RRRRRR.."]);
}

#[test]
fn an_old_file_has_its_only_text_without_a_time() {
    let text = document("Buoy", "oo", "");
    let layer = format!(
        r#"{{"ty":5,"ip":0,"op":100,"ks":{{"p":{{"a":0,"k":[1,2]}}}},"t":{{"d":{text}}}}}"#
    );
    let file = format!(r#"{SQUARE_O_AND_NARROW_SPACE},"layers":[{layer}]"#);
    let shown = picture_at(movie([8, 6], &file), 0.0);
    assert_eq!(shown.rows()[1], ".RRRR...");
}

#[test]
fn a_letter_without_an_outline_is_told() {
    let empty = SQUARE_O_AND_NARROW_SPACE.replace(r#""ch":" ""#, r#""ch":"~""#);
    let text = layer(&[(0, document("Buoy", "o~o", ""))], [0.0, 2.0]);
    let movie = movie([8, 6], &format!(r#"{empty},"layers":[{text}]"#));
    let told = "layer “Sign”: the letter “~”, which has no outline";
    assert_eq!(movie.not_drawn, [told]);
}

#[test]
fn a_font_that_is_not_in_the_file_is_that_of_the_app_and_is_told() {
    let large = document("Roboto-Bold", "I", r#","s":20"#).replace(r#""s":2,"#, "");
    let file = format!(r#""layers":[{}]"#, layer(&[(0, large)], [4.0, 18.0]));
    let movie = movie([20, 20], &file);
    assert_eq!(
        movie.not_drawn,
        ["layer “Sign”: the font “Roboto-Bold”, which is not in the file"]
    );
    let rows = picture_at(movie, 0.0).rows();
    let inked = rows.iter().filter(|row| row.contains(['R', 'r'])).count();
    assert!((12..=17).contains(&inked), "{rows:?}");
    assert!(!rows[18].contains('R'), "it stands on its line");
}
