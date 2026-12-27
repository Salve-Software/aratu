//! A picture of somebody.

use std::rc::Rc;

use aratu_ui::images::blank;
use aratu_ui::{
    Element, ImageSource, ImageState, IntoProp, IntoText, Rgba, Weight, icon, image, memo, row,
    show, signal, text,
};

use crate::fixed::is_fixed;
use crate::icons;
use crate::theme;

const SIZE: f32 = 40.0;
const LETTERS: f32 = 0.4;
const FIGURE: f32 = 0.6;

type Read<T> = Rc<dyn Fn() -> T>;

/// An avatar that is being described. It becomes an element when it is given to a parent.
#[must_use]
pub struct Avatar {
    name: Box<dyn Fn() -> String>,
    has_fixed_name: bool,
    image: Option<Read<Option<ImageSource>>>,
    has_fixed_image: bool,
    size: f32,
    color: Option<Read<Rgba>>,
}

/// A round picture of somebody, with the first letters of the name while no `image` is there. A screen
/// reader passes over it, for the name is beside it.
pub fn avatar<Kind: 'static>(name: impl IntoText<Kind>) -> Avatar {
    Avatar {
        name: name.into_text_reader(),
        has_fixed_name: is_fixed::<Kind>(),
        image: None,
        has_fixed_image: false,
        size: SIZE,
        color: None,
    }
}

impl Avatar {
    /// Shows an image in place of the letters, if there is one and once it is there, as in
    /// `photo.map(ImageSource::url)`.
    pub fn image<Kind: 'static>(mut self, image: impl IntoProp<Option<ImageSource>, Kind>) -> Self {
        self.has_fixed_image = is_fixed::<Kind>();
        self.image = Some(image.into_reader().into());
        self
    }

    /// Sets how wide and tall it is, which is 40 points if not set.
    pub fn size(mut self, size: f32) -> Self {
        self.size = size;
        self
    }

    /// Puts the letters on a color, such as one of this person's own.
    pub fn color<Kind>(mut self, color: impl IntoProp<Rgba, Kind>) -> Self {
        self.color = Some(color.into_reader().into());
        self
    }
}

impl From<Avatar> for Element {
    #[track_caller]
    fn from(avatar: Avatar) -> Self {
        let Avatar { name, size, .. } = avatar;
        let ink = {
            let color = avatar.color.clone();
            move || match &color {
                Some(color) => theme::readable_on(color()),
                None => theme::accent().mix(theme::text(), 0.3),
            }
        };
        let color = avatar.color;
        let ground = move || match &color {
            Some(color) => color(),
            None => theme::surface().mix(theme::accent(), 0.16),
        };
        let person = ink.clone();
        let figure = move || {
            let figure = icon(icons::PERSON).font_size(size * FIGURE);
            figure.max_text_scale(1.0).color(person.clone())
        };
        let words = move |letters: Element| {
            let letters = letters.font_size(size * LETTERS).max_text_scale(1.0);
            letters.weight(Weight::SEMIBOLD).color(ink).max_lines(1)
        };
        let inside = row().center().accessibility_hidden();
        let inside = if avatar.has_fixed_name {
            let letters = first_letters(&name());
            inside.child(if letters.is_empty() {
                figure()
            } else {
                words(text(letters))
            })
        } else {
            let letters = memo(move || first_letters(&name()));
            let has_none = move || letters.with(String::is_empty);
            let words = words(text(letters)).hidden(has_none);
            inside.child(words).child(show(has_none, figure))
        };
        let has_fixed_image = avatar.has_fixed_image;
        let image = avatar.image;
        let image = image.and_then(|source| picture(source, has_fixed_image, size));
        let (inside, image) = match image {
            Some((picture, is_seen)) => (inside.hidden(is_seen), Some(picture)),
            None => (inside, None),
        };
        row()
            .size(size, size)
            .shrink(0.0)
            .center()
            .radius(size / 2.0)
            .background(ground)
            .child(inside)
            .children(image)
    }
}

type IsSeen = Box<dyn Fn() -> bool>;

// Also tells whether it is seen, for the letters to leave then.
fn picture(
    source: Read<Option<ImageSource>>,
    is_fixed: bool,
    size: f32,
) -> Option<(Element, IsSeen)> {
    let state = signal(ImageState::Loading);
    let is_shown = move || state.get() == ImageState::Shown;
    let round = move |picture: Element| {
        let picture = picture.size(size, size).radius(size / 2.0);
        picture.image_state(state)
    };
    let (picture, is_seen): (_, IsSeen) = if is_fixed {
        (round(image(source()?)), Box::new(is_shown))
    } else {
        let has_one = {
            let source = Rc::clone(&source);
            memo(move || source().is_some())
        };
        let nothing = || ImageSource::Pixels(blank([1, 1], Rgba::TRANSPARENT));
        let picture = move || {
            let source = Rc::clone(&source);
            state.set(ImageState::Loading);
            round(image(move || source().unwrap_or_else(nothing)))
        };
        let is_seen = move || has_one.get() && is_shown();
        (show(has_one, picture), Box::new(is_seen))
    };
    let picture = picture.absolute().inset(0.0).accessibility_hidden();
    Some((picture, is_seen))
}

fn first_letters(name: &str) -> String {
    let first = |word: &str| word.chars().find(|letter| letter.is_alphanumeric());
    let mut letters = name.split_whitespace().filter_map(first);
    let first = letters.next();
    let both = first.into_iter().chain(letters.next_back());
    both.flat_map(char::to_uppercase).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_letters_are_those_of_the_first_and_the_last_name() {
        let expected = [
            ("Ana Ribeiro", "AR"),
            ("ana maria de souza", "AS"),
            ("Ana", "A"),
            ("  Édipo  ", "É"),
            ("Ana (work)", "AW"),
            ("Ana 🌊", "A"),
            ("田中 太郎", "田太"),
            ("42", "4"),
            ("", ""),
            ("🌊 —", ""),
        ];
        for (name, letters) in expected {
            assert_eq!(first_letters(name), letters, "{name:?}");
        }
    }
}
