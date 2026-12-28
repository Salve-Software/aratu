use std::sync::Arc;
use std::time::Duration;

use super::*;
use crate::images::{Format, Size, blank, decode, encode, size_of};
use crate::net::{Response, respond_after};
use crate::{
    Appearance, Fit, Gradient, Headless, ImageSource, Material, Shadow, animate, column, image,
    light_dark, row, signal, spawn, text, window_size,
};

const RED: Rgba = Rgba([255, 0, 0, 255]);
const BLUE: Rgba = Rgba([0, 0, 255, 255]);

fn open(root: impl FnOnce() -> Element) -> Headless {
    Headless::new(100.0, 100.0, 2.0, root)
}

fn made(picture: impl FnOnce() -> Picture) -> Image {
    let made = signal(None);
    let mut app = open(|| {
        let picture = picture();
        spawn(async move { made.set(Some(picture.await)) });
        column()
    });
    app.settle();
    made.get().expect("a picture")
}

fn pixel(image: &Image, [x, y]: [u32; 2]) -> [u8; 4] {
    let at = (y * image.width() + x) as usize * 4;
    image.pixels()[at..at + 4].try_into().expect("four bytes")
}

fn size(image: &Image) -> [u32; 2] {
    [image.width(), image.height()]
}

#[test]
fn it_is_as_wide_as_asked_and_as_high_as_the_element() {
    let boxes = || {
        let red = row().height(30.0).background(RED);
        let blue = row().size(10.0, 20.0).background(BLUE);
        column().child(red).child(blue)
    };
    let image = made(|| picture(40.0, boxes));
    assert_eq!(
        size(&image),
        [80, 100],
        "two pixels for each point, as the screen"
    );
    assert_eq!(pixel(&image, [79, 59]), RED.0);
    assert_eq!(pixel(&image, [19, 60]), BLUE.0);
    assert_eq!(
        pixel(&image, [20, 60]),
        Rgba::WHITE.0,
        "behind it is the app"
    );
    let sharp = made(|| picture(40.0, boxes).pixels_per_point(3.0));
    assert_eq!(size(&sharp), [120, 150]);
}

#[test]
fn it_is_high_enough_for_all_and_small_enough_for_the_memory() {
    let rows = |count: usize| {
        let height = |at| if at + 1 == count { 10.0 } else { 100.0 };
        let color = |at| if at + 1 == count { BLUE } else { RED };
        column().children((0..count).map(move |at| {
            let row = row().height(height(at)).shrink(0.0);
            row.background(color(at))
        }))
    };
    let high = made(move || picture(20.0, move || rows(40)).pixels_per_point(1.0));
    assert_eq!(size(&high), [20, 3_910]);
    assert_eq!(pixel(&high, [10, 3_899]), RED.0);
    assert_eq!(pixel(&high, [10, 3_905]), BLUE.0);

    let too_high = made(move || picture(1_000.0, move || rows(201)).pixels_per_point(3.0));
    let [width, height] = size(&too_high);
    let pixels = f64::from(width) * f64::from(height);
    assert!((22e6..=25e6).contains(&pixels), "{width} by {height}");
    assert_eq!(pixel(&too_high, [10, height - 20]), RED.0);
    assert_eq!(
        pixel(&too_high, [10, height - 3]),
        BLUE.0,
        "all of it, and less sharp"
    );
}

#[test]
fn it_looks_as_the_app_unless_told_otherwise() {
    let dyed = || row().height(10.0).background(light_dark(RED, BLUE));
    let color_in = |other: Option<Appearance>| {
        let made = signal(None);
        let mut app = open(column);
        app.set_appearance(Appearance::Dark);
        app.reload(move || {
            let dyed = picture(10.0, dyed);
            let dyed = match other {
                Some(appearance) => dyed.appearance(appearance),
                None => dyed,
            };
            spawn(async move { made.set(Some(dyed.await)) });
            column()
        });
        app.settle();
        pixel(&made.get().expect("a picture"), [5, 5])
    };
    assert_eq!(color_in(None), BLUE.0);
    assert_eq!(color_in(Some(Appearance::Light)), RED.0);
}

#[test]
fn what_is_behind_it_can_be_clear() {
    let half = || row().size(5.0, 10.0).background(RED);
    let image = made(|| picture(10.0, half).background(Rgba::TRANSPARENT));
    assert_eq!(pixel(&image, [5, 5]), RED.0);
    assert_eq!(pixel(&image, [15, 5]), [0; 4]);
}

#[test]
fn its_letters_have_the_size_that_the_user_chose_or_another() {
    let words = || text("low tide at six in the morning");
    let height_with = |scale: Option<f32>| {
        let image = made(move || {
            let words = picture(200.0, words);
            match scale {
                Some(scale) => words.text_scale(scale),
                None => words,
            }
        });
        image.height()
    };
    assert_eq!(height_with(None), height_with(Some(1.0)));
    assert!(height_with(Some(2.0)) > height_with(None));
}

#[test]
fn it_waits_for_its_images() {
    let file = encode(&blank([8, 8], BLUE), Format::Png).expect("a PNG");
    let bytes: Arc<[u8]> = file.into();
    let shown = made(move || {
        picture(20.0, move || {
            let source = ImageSource::from(Arc::clone(&bytes));
            image(source).size(20.0, 20.0).fit(Fit::Cover)
        })
    });
    assert_eq!(pixel(&shown, [20, 20]), BLUE.0);
}

#[test]
fn the_server_of_a_test_has_its_images_too() {
    let card = || {
        let photo = image(ImageSource::url("https://tide.example/boat.png"));
        column().child(photo.size(20.0, 20.0)).background(RED)
    };
    let without = made(|| picture(20.0, card));
    assert_eq!(pixel(&without, [20, 20]), RED.0, "there is no server");

    let file = encode(&blank([8, 8], BLUE), Format::Png).expect("a PNG");
    let answer = Response {
        status: 200,
        body: file,
        ..Response::default()
    };
    respond_after(Duration::from_secs(2), move |_| Ok(answer.clone()));
    let shown = made(|| picture(20.0, card));
    assert_eq!(pixel(&shown, [20, 20]), BLUE.0);
}

#[test]
fn what_moves_is_where_it_goes() {
    let bar = || {
        let width = signal(0.0);
        animate(width, 20.0, 2.0);
        row().width(width).height(10.0).background(RED)
    };
    let image = made(|| picture(20.0, bar));
    assert_eq!(pixel(&image, [39, 5]), RED.0);
}

#[test]
fn the_screen_knows_nothing_of_it() {
    let (made, count) = (signal(None), signal(0));
    let mut app = open(move || {
        let (width, sized) = (
            window_size()[0],
            picture(30.0, || text(|| format!("{}", window_size()[0]))),
        );
        spawn(async move { made.set(Some(sized.await)) });
        text(move || format!("{width} {}", count.get())).padding(20.0)
    });
    app.settle();
    count.set(1);
    app.settle();
    assert_eq!(app.read(), ["100 1"]);
    assert_eq!(made.get().map(|image: Image| image.width()), Some(60));
}

#[test]
#[should_panic(expected = "no such boat")]
fn a_panic_in_it_is_told_to_the_app() {
    made(|| picture(20.0, || panic!("no such boat")));
}

#[test]
fn it_goes_to_a_file_in_the_format_of_its_name() {
    let mut app = open(column);
    let folder = Headless::directory().join("shared");
    let written = signal(Vec::new());
    let names = ["card.png", "card.png", "card.webp"].map(|name| folder.join(name));
    let files = names.clone();
    app.reload(move || {
        spawn(async move {
            for (at, file) in files.into_iter().enumerate() {
                let high = 10.0 * (at + 1) as f32;
                let card = picture(20.0, move || row().height(high).background(RED));
                let result = card.save_to(file).await.map_err(|error| error.kind());
                written.update(|written| written.push(result));
            }
        });
        column()
    });
    app.settle();
    let refused = Err(io::ErrorKind::InvalidInput);
    assert_eq!(written.get(), [Ok(()), Ok(()), refused]);
    let file = fs::read(&names[0]).expect("a file");
    assert_eq!(size_of(&file), Some([40.0, 40.0]), "the second one");
    let left = fs::read_dir(folder).expect("a folder").count();
    assert_eq!(left, 1, "and nothing beside it");
}

#[test]
fn a_file_has_the_pixels_of_the_picture() {
    let card = || {
        let sky = Gradient::new([RED, BLUE]);
        let sun = row().size(60.0, 60.0).radius(30.0).background(RED);
        let sun = sun.shadow(Shadow::new(12.0));
        let words = text("Low tide at six, and a boat that waits for it").font_size(28.0);
        column()
            .padding(20.0)
            .gap(90.0)
            .gradient(sky)
            .children([sun, words])
    };
    let mut app = open(column);
    let file = Headless::directory().join("card.png");
    let (made, written) = (signal(None), file.clone());
    app.reload(move || {
        spawn(async move {
            let look = |card: Picture| card.background(Rgba::TRANSPARENT).pixels_per_point(3.0);
            let is_written = look(picture(200.0, card)).save_to(written).await.is_ok();
            made.set(Some((look(picture(200.0, card)).await, is_written)));
        });
        column()
    });
    app.settle();
    let (image, is_written) = made.get().expect("a picture");
    assert!(
        is_written && image.height() > 2 * 256,
        "{image:?} is of several strips"
    );
    let file = fs::read(file).expect("a file");
    assert_eq!(decode(&file, Size::Whole).expect("a PNG"), image);
}

#[test]
fn a_file_that_cannot_be_written_leaves_nothing() {
    let mut app = open(column);
    let folder = Headless::directory();
    let (taken, told) = (folder.join("card.png"), signal(None));
    fs::create_dir_all(taken.join("something in it")).expect("a folder with that name");
    app.reload(move || {
        let card = picture(20.0, || row().height(20.0));
        spawn(async move { told.set(Some(card.save_to(taken).await.is_err())) });
        column()
    });
    app.settle();
    assert_eq!(told.get(), Some(true));
    assert_eq!(fs::read_dir(folder).expect("a folder").count(), 1);
}

#[test]
fn a_material_is_a_color_as_nothing_is_behind_it() {
    let bar = || row().height(10.0).background(RED).material(Material::BAR);
    let image = made(|| picture(20.0, bar));
    assert_eq!(pixel(&image, [20, 10]), RED.0);
}

#[test]
fn several_are_made_at_the_same_time() {
    let made = signal(Vec::new());
    let mut app = open(move || {
        for width in 1..=12 {
            let bar = move || {
                row()
                    .height(10.0)
                    .background(if width % 2 == 0 { RED } else { BLUE })
            };
            let bar = picture(width as f32, bar);
            spawn(async move {
                let bar = bar.await;
                made.update(|made| made.push((width, bar)));
            });
        }
        column()
    });
    app.settle();
    let made = made.get();
    assert_eq!(made.len(), 12);
    for (width, bar) in made {
        assert_eq!(size(&bar), [2 * width, 20]);
        let color = if width % 2 == 0 { RED } else { BLUE };
        assert_eq!(pixel(&bar, [2 * width - 1, 19]), color.0);
    }
}
