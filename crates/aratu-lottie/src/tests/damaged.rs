//! A damaged file is refused or shown in part. It never panics, nor takes long or much memory.

use std::sync::Arc;

use aratu_damage::read_damaged_text;
use aratu_ui::{Image, Rgba};

use crate::parts::Parts;
use crate::pictures::{Look, Shown};
use crate::read::{Error, read};
use crate::ways::Rule;

const EVERYTHING: &str = r##"{"v":"5.9.0","fr":30,"ip":0,"op":90,"w":60,"h":40,"nm":"Harbor","ddd":0,
"markers":[{"cm":"open","tm":0,"dr":30},{"cm":"reduced motion","tm":60}],
"slots":{"accent":{"p":{"a":0,"k":[0.2,0.4,0.9]}}},
"fonts":{"list":[{"fName":"Sea","fFamily":"Sea","fStyle":"Bold","ascent":72}]},
"chars":[{"ch":"a","size":20,"style":"Bold","w":50,"fFamily":"Sea","data":{"shapes":[{"ty":"gr","it":[
 {"ty":"sh","ks":{"a":0,"k":{"i":[[0,0],[0,0],[0,0]],"o":[[0,0],[0,0],[0,0]],"v":[[0,0],[40,0],[20,-60]],"c":true}}}]}]}}],
"assets":[
 {"id":"wave","layers":[
  {"ty":4,"ind":1,"ip":0,"op":60,"st":0,"ks":{"p":{"a":1,"k":[{"t":0,"s":[0,20],"to":[5,-3],"ti":[-4,2],"i":{"x":0.6,"y":1},"o":{"x":0.3,"y":0}},{"t":40,"s":[30,20]}]}},
   "shapes":[{"ty":"el","p":{"a":0,"k":[5,5]},"s":{"a":1,"k":[{"t":0,"s":[4,4],"i":{"x":[0.5],"y":[1]},"o":{"x":[0.5],"y":[0]}},{"t":30,"s":[12,6]}]}},
    {"ty":"gf","o":{"a":0,"k":90},"r":1,"t":1,"s":{"a":0,"k":[0,0]},"e":{"a":0,"k":[10,0]},"g":{"p":2,"k":{"a":0,"k":[0,1,0,0,1,0,0,1,0,1,1,0.2]}}}]}]},
 {"id":"pixel","w":4,"h":4,"e":1,"u":"","p":"data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAADUlEQVR42mP8z8DwHwAFBQIAX8jx0gAAAABJRU5ErkJggg=="}],
"layers":[
 {"ty":3,"ind":9,"ip":0,"op":90,"ks":{"r":{"a":1,"k":[{"t":0,"s":[0],"h":1},{"t":45,"s":[30]}]},"s":{"a":0,"k":[90,110]},"sk":{"a":0,"k":10},"sa":{"a":0,"k":20}}},
 {"ty":4,"ind":1,"nm":"Trim","parent":9,"ip":0,"op":90,"ks":{"o":{"a":1,"k":[{"t":0,"s":[0],"i":{"x":[0.6],"y":[1]},"o":{"x":[0.4],"y":[0]}},{"t":9,"s":[100]}]}},
  "shapes":[{"ty":"gr","nm":"Line","it":[{"ty":"sh","ks":{"a":1,"k":[{"t":0,"s":[{"i":[[0,0],[1,1],[0,0]],"o":[[2,2],[0,0],[0,0]],"v":[[2,30],[20,10],[40,30]],"c":false}],"i":{"x":0.6,"y":1},"o":{"x":0.4,"y":0}},{"t":60,"s":[{"i":[[0,0],[1,1],[0,0]],"o":[[2,2],[0,0],[0,0]],"v":[[2,20],[20,30],[40,10]],"c":false}]}]}},
   {"ty":"tm","s":{"a":0,"k":10},"e":{"a":1,"k":[{"t":0,"s":[10],"i":{"x":[0.6],"y":[1]},"o":{"x":[0.4],"y":[0]}},{"t":60,"s":[100]}]},"o":{"a":0,"k":30},"m":2},
   {"ty":"st","nm":"Ink","c":{"sid":"accent"},"o":{"a":0,"k":80},"w":{"a":0,"k":3},"lc":2,"lj":2,"d":[{"n":"d","v":{"a":0,"k":4}},{"n":"g","v":{"a":0,"k":2}},{"n":"o","v":{"a":0,"k":1}}]},
   {"ty":"tr","p":{"a":0,"k":{"s":true,"x":3,"y":2}},"a":{"a":0,"k":[1,1]}}]}]},
 {"ty":4,"ind":2,"ip":3,"op":80,"hasMask":true,"masksProperties":[
   {"mode":"a","pt":{"a":0,"k":{"i":[[0,0],[0,0],[0,0]],"o":[[0,0],[0,0],[0,0]],"v":[[0,0],[50,0],[25,40]],"c":true}},"o":{"a":0,"k":90},"x":{"a":0,"k":2}},
   {"mode":"s","inv":true,"pt":{"a":0,"k":{"i":[[0,0],[0,0],[0,0]],"o":[[0,0],[0,0],[0,0]],"v":[[0,0],[50,0],[25,40]],"c":true}},"o":{"a":0,"k":50},"x":{"a":0,"k":-1}},
   {"mode":"f","pt":{"a":0,"k":{"i":[[0,0],[0,0],[0,0]],"o":[[0,0],[0,0],[0,0]],"v":[[9,9],[20,9],[9,30]],"c":true}},"o":{"a":0,"k":50}}],
  "shapes":[{"ty":"sr","sy":1,"pt":{"a":0,"k":5},"p":{"a":0,"k":[30,20]},"r":{"a":0,"k":9},"ir":{"a":0,"k":6},"is":{"a":0,"k":20},"or":{"a":0,"k":15},"os":{"a":0,"k":10}},
   {"ty":"rc","d":3,"p":{"a":0,"k":[30,20]},"s":{"a":0,"k":[20,10]},"r":{"a":0,"k":3}},{"ty":"rd","r":{"a":0,"k":2}},{"ty":"mm","mm":3},
   {"ty":"rp","c":{"a":0,"k":3},"o":{"a":0,"k":0.5},"m":1,"tr":{"p":{"a":0,"k":[6,1]},"a":{"a":0,"k":[2,2]},"s":{"a":0,"k":[90,-90]},"r":{"a":0,"k":15},"so":{"a":0,"k":100},"eo":{"a":0,"k":20}}},
   {"ty":"fl","nm":"Paint","c":{"a":1,"k":[{"t":0,"s":[1,0,0,1]},{"t":50,"s":[0,255,0,255]}]},"o":{"a":0,"k":70},"r":2},
   {"ty":"gs","o":{"a":0,"k":90},"w":{"a":0,"k":1},"t":2,"s":{"a":0,"k":[30,20]},"e":{"a":0,"k":[45,20]},"h":{"a":0,"k":40},"a":{"a":0,"k":30},"g":{"p":2,"k":{"a":0,"k":[0,1,1,0,1,0,0,1]}}}]},
 {"ty":0,"ind":3,"refId":"wave","ip":0,"op":90,"st":-5,"sr":1.5,"w":40,"h":30,"tm":{"a":1,"k":[{"t":0,"s":[0],"i":{"x":[1],"y":[1]},"o":{"x":[0],"y":[0]}},{"t":90,"s":[2]}]},"tt":2,"ks":{"p":{"a":0,"k":[4,4]}}},
 {"ty":1,"ind":4,"ip":0,"op":70,"sw":30,"sh":20,"sc":"#2266aa","ks":{"r":{"a":0,"k":12}}},
 {"ty":2,"ind":5,"refId":"pixel","ip":0,"op":90,"tt":3,"tp":4,"ao":1,"ks":{"s":{"a":0,"k":[900,900]}}},
 {"ty":5,"ind":6,"nm":"Words","ip":0,"op":90,"t":{"d":{"k":[{"t":0,"s":{"f":"Sea","s":12,"t":"aa\raaa","j":2,"tr":20,"lh":14,"ls":1,"fc":[0,0,0],"sc":[1,0,0],"sw":0.5,"sz":[20,40],"ps":[2,3]}},{"t":40,"s":{"f":"Sea","s":9,"t":"a a a","j":1,"fc":[0,0,1]}}]}},"ks":{"p":{"a":0,"k":[30,20]}}}
]}"##;

fn show(file: &str) -> Result<usize, Error> {
    let movie = Arc::new(read(file.as_bytes())?);
    let rules = ["Paint", "Line/Ink"].map(|name| Rule::of(name, &movie));
    assert!(movie.ways().len() < 100);
    let parts = Parts::new(Arc::clone(&movie), movie.frames, rules.into());
    let longest = movie.size[0].max(movie.size[1]);
    let look = Look {
        points_of_a_unit: [48.0 / longest; 2],
        density: 1.0,
        colors: vec![Rgba::BLACK, Rgba::WHITE],
    };
    let place = std::convert::identity::<Image>;
    let pictures = look.clone().paint_sprites(&parts, place);
    let Shown::Sprites(all) = &pictures.shown else {
        panic!("the sprites");
    };
    assert_eq!(all.len(), parts.sprites.len());
    let [first, last] = parts.stage.passes;
    for part in [0.0, 0.3, 1.0] {
        let time = first + (last - first) * part;
        look.clone().paint_moment(&parts, time, place);
        let moment = parts.stage.at(time);
        for (at, sprite) in parts.sprites.iter().enumerate() {
            let there = parts.stage.map(&moment, sprite.space, crate::stage::ROOT);
            assert!(there.0.iter().all(|side| !side.is_nan()), "{there:?}");
            parts.run_at(at, time);
        }
    }
    parts.moment_to_stand_at();
    Ok(parts.sprites.len())
}

#[test]
fn a_damaged_file_is_shown_or_refused() {
    let movie = read(EVERYTHING.as_bytes()).expect("a movie");
    let line = "a stroke around merged paths";
    assert_eq!(movie.not_drawn, [line]);
    assert!(show(EVERYTHING).expect("a movie") >= 4);
    read_damaged_text(EVERYTHING, |copy| {
        let _ = show(copy);
    });
}

fn with(assets: &str, layers: &str) -> String {
    format!(r#"{{"w":9,"h":9,"fr":30,"ip":0,"op":9,"assets":[{assets}],"layers":[{layers}]}}"#)
}

#[test]
fn a_composition_in_itself_or_a_million_times_in_another_is_refused() {
    let of = |comp: &str| format!(r#"{{"ty":0,"refId":"{comp}","ip":0,"op":9}}"#);
    let comp = |id: &str, layers: &str| format!(r#"{{"id":"{id}","layers":[{layers}]}}"#);
    let circle = [comp("a", &of("b")), comp("b", &of("a"))].join(",");
    assert_eq!(show(&with(&circle, &of("a"))), Err(Error::TooLarge));
    let ten = |of: String| [of.as_str(); 10].join(",");
    let more = [
        comp("a", r#"{"ty":3}"#),
        comp("b", &ten(of("a"))),
        comp("c", &ten(of("b"))),
        comp("d", &ten(of("c"))),
        comp("e", &ten(of("d"))),
    ];
    assert!(show(&with(&more.join(","), &of("c"))).is_ok());
    assert_eq!(show(&with(&more.join(","), &of("e"))), Err(Error::TooLarge));
    let matte = |own: u32, other: u32| format!(r#"{{"ty":3,"ind":{own},"tt":1,"tp":{other}}}"#);
    let mattes = [matte(1, 2), matte(2, 1)].join(",");
    assert_eq!(show(&with("", &mattes)), Err(Error::TooLarge));
}

#[test]
fn what_repeats_what_repeats_is_drawn_in_part_and_soon() {
    let shape = r#"{"ty":"el","p":{"a":0,"k":[4,4]},"s":{"a":0,"k":[3,3]}}"#;
    let fill = r#"{"ty":"fl","c":{"a":0,"k":[1,0,0]},"o":{"a":0,"k":100}}"#;
    let again = r#"{"ty":"rp","c":{"a":0,"k":100000},"o":{"a":0,"k":0},"m":1,"tr":{}}"#;
    let shapes = [&[shape, fill][..], &[again; 40]].concat().join(",");
    let layer = format!(r#"{{"ty":4,"ip":0,"op":9,"shapes":[{shapes}]}}"#);
    let began = std::time::Instant::now();
    show(&with("", &[layer.as_str(); 60].join(","))).expect("a movie");
    assert!(began.elapsed().as_secs() < 20, "{:?}", began.elapsed());
}

#[test]
fn a_file_that_is_too_long_is_not_read() {
    let file = " ".repeat((32 << 20) + 1);
    assert_eq!(read(file.as_bytes()).err(), Some(Error::TooLarge));
}
