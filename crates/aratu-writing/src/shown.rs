//! What a paragraph shows of a text. Only the lines that are others than before are laid out again.

use std::cell::RefCell;
use std::ops::Range;
use std::rc::Rc;

use aratu_text::{LineLook, Paragraph, TextSystem};
use aratu_ui::{Boxes, Composition, KeptLink};

use crate::RichText;
use crate::line::{Line, Numbers};
use crate::looks::{Colors, look_of, styled};

pub(crate) type Composing = Option<(usize, Rc<str>)>;

#[derive(Default)]
struct Shown {
    text: Option<RichText>,
    looks: Vec<LineLook>,
    colors: Option<Colors>,
}

// Which lines of the first are others in the second. A line is shared by all texts that have it.
fn others(one: &[Rc<Line>], other: &[Rc<Line>]) -> [Range<usize>; 2] {
    let alike = |(one, other): &(&Rc<Line>, &Rc<Line>)| Rc::ptr_eq(one, other);
    let ahead = one.iter().zip(other).take_while(alike).count();
    let rest = (one[ahead..].iter().rev()).zip(other[ahead..].iter().rev());
    let behind = rest.take_while(alike).count();
    [ahead..one.len() - behind, ahead..other.len() - behind]
}

fn numbers_before(lines: &[Rc<Line>], at: usize) -> Numbers {
    let of_list = lines[..at]
        .iter()
        .rev()
        .take_while(|line| line.kind.is_item());
    let mut numbers = Numbers::default();
    for line in &lines[at - of_list.count()..at] {
        numbers.of(line);
    }
    numbers
}

impl Shown {
    fn show(
        &mut self,
        text: &RichText,
        (colors, hint): (Colors, &str),
        system: &mut TextSystem,
        paragraph: &mut Paragraph,
    ) {
        let text = if text.is_empty() {
            RichText::from(hint)
        } else {
            text.clone()
        };
        let lines = text.lines();
        let before = self.text.as_ref().map_or(&[][..], RichText::lines);
        let is_new = self.colors != Some(colors) || paragraph.styled_lines() != before.len();
        let [old, new] = if is_new {
            [0..paragraph.styled_lines(), 0..lines.len()]
        } else {
            others(before, lines)
        };
        let mut numbers = numbers_before(lines, new.start);
        let mut last = new.start.checked_sub(1).map(|last| lines[last].kind);
        let mut look = |line: &Rc<Line>| {
            let look = look_of(line, last, numbers.of(line), &colors);
            last = Some(line.kind);
            look
        };
        let mut looks: Vec<LineLook> = lines[new.clone()].iter().map(&mut look).collect();
        let after = lines[new.end..].iter().zip(self.looks.iter().skip(old.end));
        let mut count = looks.len();
        for (line, before) in after {
            looks.push(look(line));
            let is_other = looks.last() != Some(before);
            if is_other {
                count = looks.len();
            } else if line.level == 0 {
                break;
            }
        }
        looks.truncate(count);
        let old = old.start..old.end + count - new.len();
        let by = lines[new.start..].iter().zip(&looks);
        let by = by.map(|(line, look)| styled(line, look.clone(), &colors));
        if !(old.is_empty() && looks.is_empty()) {
            system.set_lines(paragraph, old.clone(), by.collect());
        }
        self.looks.splice(old.clone(), looks);
        (self.text, self.colors) = (Some(text), Some(colors));
    }
}

// Tells an element what it shows, each time that a signal which one of the closures reads changes.
pub(crate) fn composer(
    text: impl Fn() -> RichText + 'static,
    links: impl Fn(&RichText) -> Vec<(Range<usize>, KeptLink)> + 'static,
    boxes: Rc<dyn Boxes>,
    composing: impl Fn() -> Composing + 'static,
) -> impl FnMut() -> Composition {
    let shown = Rc::new(RefCell::new(Shown::default()));
    move || {
        let (text, colors) = (text(), Colors::now());
        let mut seen = text.clone();
        if let Some((at, words)) = composing() {
            seen.replace(at..at, &*words);
        }
        let shown = Rc::clone(&shown);
        Composition {
            text: text.plain(),
            objects: text.objects(),
            links: links(&text),
            boxes: text.has_boxes().then(|| Rc::clone(&boxes)),
            show: Box::new(move |system, paragraph, hint| {
                let mut shown = shown.borrow_mut();
                shown.show(&seen, (colors, hint), system, paragraph);
            }),
        }
    }
}
