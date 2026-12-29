//! What the host does for a text that another crate keeps. `kept_text` puts these functions there, so that
//! an app without such a text does not have them.

use std::any::Any;
use std::ops::Range;
use std::rc::Rc;

use aratu_reactive::batch;
use aratu_scene::Rect;
use aratu_shell::{Access, AccessState, Key, Modifiers, Role, clipboard};
use rustc_hash::FxHashMap;

use super::access::AccessContext;
use super::fields::field::{Before, Field};
use super::fields::selection::tell_selections;
use super::flush::intersection;
use super::links::{Link, LinkRef, id_of_part, tap_link};
use super::nodes::NodeRef;
use super::text_grounds::GROUNDS;
use super::text_input::type_text;
use super::{Host, read, with};
use crate::clock;
use crate::element::fields::Target;
use crate::headless::device::{set_test_clipboard, test_clipboard, test_clipboard_html};
use crate::kept_text::{Boxes, Composition, FieldEdit, Keeper, KeptBox, KeptLink};
use crate::tape::fact;

type BoxesOfTexts = FxHashMap<usize, (NodeRef, Rc<dyn Boxes>)>;

#[derive(Default)]
pub(super) struct KeptTexts {
    pub(super) hooks: Option<&'static Hooks>,
    boxes: Option<Box<dyn Any>>,
}

type Elements = fn(&Host, [usize; 2], Rect, AccessContext) -> Option<Vec<Access>>;
pub(crate) type Written = fn(&Field, &Before) -> Option<Box<dyn FnOnce()>>;

pub(super) struct Hooks {
    pub(super) press: fn(Key, Modifiers) -> bool,
    pub(super) tell_composing: fn(),
    pub(super) box_at: fn(&Host, usize, [f32; 2]) -> Option<usize>,
    pub(super) tap_box: fn(NodeRef, usize),
    pub(super) tap_told: fn(NodeRef, usize) -> bool,
    pub(super) elements: Elements,
}

const ALL: &Hooks = &Hooks {
    press,
    tell_composing,
    box_at: Host::box_at,
    tap_box,
    tap_told,
    elements: Host::kept_elements,
};

const NUMBERS_OF_A_KIND: usize = 127;

pub(super) fn hooks() -> Option<&'static Hooks> {
    read(|host| host.kept.hooks)
}

pub(crate) fn show(node: usize, now: Composition) {
    with(|host| host.show_composition(node, now));
}

fn keeper_of(field: &Field) -> Option<Rc<dyn Keeper>> {
    match field.value.as_ref()? {
        Target::Plain(_) => None,
        Target::Kept(keeper, _) => Some(Rc::clone(keeper)),
    }
}

fn focused_keeper() -> Option<Rc<dyn Keeper>> {
    read(|host| keeper_of(&host.fields[host.fields.focused?]))
}

pub(crate) fn written(field: &Field, before: &Before) -> Option<Box<dyn FnOnce()>> {
    let keeper = keeper_of(field)?;
    let edit = field.editing.change_from(&before.text, before.caret);
    Some(Box::new(move || tell_keeper(&*keeper, edit)))
}

fn tell_keeper(keeper: &dyn Keeper, edit: FieldEdit) {
    let caret = batch(|| {
        let caret = keeper.edit(edit);
        if caret.is_none() {
            tell_selections();
        }
        caret
    });
    if let Some(at) = caret {
        with(|host| host.put_caret(at));
        tell_selections();
    }
}

fn press(key: Key, modifiers: Modifiers) -> bool {
    let is_shortcut = modifiers.command || key == Key::Tab;
    let Some(keeper) = focused_keeper().filter(|_| is_shortcut) else {
        return false;
    };
    if keeper.press(key, modifiers) {
        return true;
    }
    match key {
        Key::Character('v') => paste(&*keeper, modifiers.shift),
        Key::Character(letter @ ('c' | 'x')) => copy(&*keeper, letter == 'x'),
        _ => return false,
    }
    true
}

fn paste(keeper: &dyn Keeper, is_plain: bool) {
    let is_test = clock::is_of_test();
    let html = match (is_plain, is_test) {
        (true, _) => None,
        (false, true) => test_clipboard_html(),
        (false, false) => fact(|| "clipboard as HTML".into(), clipboard::read_html),
    };
    if let Some(html) = html {
        if with(Host::begin_paste) {
            keeper.paste(&html);
        }
        return;
    }
    let text = if is_test {
        test_clipboard()
    } else {
        fact(|| "clipboard".into(), clipboard::read_text)
    };
    if let Some(text) = text {
        type_text(&text);
    }
}

fn copy(keeper: &dyn Keeper, is_cut: bool) {
    let selected = read(|host| {
        let editing = &host.fields[host.fields.focused?].editing;
        Some((editing.selected().to_owned(), editing.selection()))
    });
    let Some((text, part)) = selected.filter(|(text, _)| !text.is_empty()) else {
        return;
    };
    let html = keeper.copy(part);
    if clock::is_overridden() {
        set_test_clipboard(&text, Some(&html));
    } else {
        clipboard::write_styled(&text, &html);
    }
    if is_cut {
        type_text("");
    }
}

fn tell_composing() {
    let Some(keeper) = focused_keeper() else {
        return;
    };
    if let Some((at, composing)) = with(Host::take_composing) {
        keeper.compose(at, &composing);
    }
}

fn tap_box(text: NodeRef, line: usize) {
    if let Some(boxes) = read(|host| host.boxes_in(text)) {
        boxes.tap(line);
    }
}

// Of those that share a number, the one that is nearest to the middle of the window is in sight.
fn tap_told(text: NodeRef, number: usize) -> bool {
    let Some(boxes) = read(|host| host.boxes_in(text)) else {
        return false;
    };
    let nearest = read(|host| {
        let (pane, middle) = (host.pane_of(text.node), host.view.1 / 2.0);
        let away = |frame: Rect| {
            let frame = host.to_window_rect(pane, frame);
            (frame.y + frame.h / 2.0 - middle).abs()
        };
        let links = host.links_of(text.node);
        let links = links.map(|(link, frame, _)| (link.number, false, frame));
        let lines = host.label_of(text.node)?.paragraph.styled_lines();
        let boxes = (0..lines).filter_map(|line| {
            let frame = host.frame_of_box(text.node, line)?;
            Some((line, true, frame))
        });
        let sharing = links.chain(boxes).filter(|(at, is_box, _)| {
            at % NUMBERS_OF_A_KIND + usize::from(*is_box) * NUMBERS_OF_A_KIND == number
        });
        let sharing = sharing.map(|(at, is_box, frame)| (at, is_box, away(frame)));
        sharing.min_by(|one, other| one.2.total_cmp(&other.2))
    });
    match nearest {
        Some((line, true, _)) if boxes.take_taps() => boxes.tap(line),
        Some((number, false, _)) => tap_link(LinkRef { text, number }),
        _ => {}
    }
    true
}

impl Host {
    fn show_composition(&mut self, node: usize, now: Composition) {
        let field = self.field_with(node);
        let hint = field.map(|field| self.fields[field].placeholder().to_owned());
        let label = self.labels.of_node.get(node);
        let label = label.and_then(|label| self.labels.all[label].as_mut());
        let (Some(label), Some(text)) = (label, self.labels.system.as_mut()) else {
            return;
        };
        (now.show)(
            text,
            &mut label.paragraph,
            hint.as_deref().unwrap_or_default(),
        );
        self.kept.hooks = Some(ALL);
        self.labels.grounds = Some(GROUNDS);
        let links = now.links.into_iter();
        let links = links.map(|(range, KeptLink(tap))| Link::new(range, tap));
        let has_boxes = now.boxes.is_some();
        self.keep_boxes(node, now.boxes);
        self.links_changed(node, links.collect(), has_boxes);
        if let Some(field) = field {
            self.set_field_parts(field, now.text, now.objects);
        }
    }

    fn keep_boxes(&mut self, node: usize, boxes: Option<Rc<dyn Boxes>>) {
        let text = self.node_ref(node);
        let kept = self.kept.boxes.take();
        let kept = kept.and_then(|kept| kept.downcast::<BoxesOfTexts>().ok());
        let mut kept = kept.unwrap_or_default();
        match boxes {
            Some(boxes) => {
                if !kept.contains_key(&node) {
                    kept.retain(|_, (text, _)| self.is_alive(*text));
                }
                kept.insert(node, (text, boxes));
            }
            None => {
                kept.remove(&node);
            }
        }
        self.kept.boxes = Some(kept);
    }

    fn boxes_in(&self, text: NodeRef) -> Option<Rc<dyn Boxes>> {
        let kept = self.kept.boxes.as_ref()?.downcast_ref::<BoxesOfTexts>()?;
        let (own, boxes) = kept.get(&text.node)?;
        (*own == text && self.is_alive(text)).then(|| Rc::clone(boxes))
    }

    fn box_at(&self, node: usize, at: [f32; 2]) -> Option<usize> {
        let boxes = self.boxes_in(self.node_ref(node))?;
        let [x, y] = self.to_content(self.containing_pane(node), at)?;
        let label = self.label_of(node).filter(|_| boxes.take_taps())?;
        let [left, top] = self.labels.origin_in(node);
        label.paragraph.mark_at(x - left, y - top)
    }

    fn frame_of_box(&self, node: usize, line: usize) -> Option<Rect> {
        let label = self.label_of(node)?;
        let frame = label.paragraph.mark_frame(line)?;
        let [left, top] = self.labels.origin_in(node);
        Some(frame.at(left + frame.x, top + frame.y))
    }

    fn kept_elements(
        &self,
        [node, words]: [usize; 2],
        visible: Rect,
        context: AccessContext,
    ) -> Option<Vec<Access>> {
        let text = self.node_ref(words);
        let (boxes, label) = (self.boxes_in(text)?, self.label_of(words)?);
        let element = |number: usize, frame: Rect, label: &str, role: Role, state: AccessState| {
            let visible = intersection(context.bounds(frame), visible);
            (visible.w > 0.0 && visible.h > 0.0).then(|| Access {
                id: id_of_part(text, number),
                label: label.to_owned(),
                state,
                ..self.element(node, role, visible, context)
            })
        };
        let links = self.links_of(words).filter_map(|(link, frame, label)| {
            let number = link.number % NUMBERS_OF_A_KIND;
            element(number, frame, label, Role::Link, AccessState::default())
        });
        let mut told: Vec<Access> = links.collect();
        let letters_of = |letters: Range<usize>| label.paragraph.text().get(letters);
        for KeptBox {
            line,
            letters,
            is_checked,
        } in boxes.all()
        {
            let number = NUMBERS_OF_A_KIND + line % NUMBERS_OF_A_KIND;
            let state = AccessState {
                checked: Some(is_checked),
                disabled: !boxes.take_taps(),
                ..AccessState::default()
            };
            let frame = self.frame_of_box(words, line);
            let letters = letters_of(letters).filter(|letters| !letters.is_empty());
            if let (Some(frame), Some(letters)) = (frame, letters) {
                told.extend(element(number, frame, letters, Role::Button, state));
            }
        }
        told.sort_by(|one, next| one.frame[1].total_cmp(&next.frame[1]));
        Some(told)
    }

    fn begin_paste(&mut self) -> bool {
        let Some(node) = self.editing_field() else {
            return false;
        };
        self.hide_handles();
        self.fields[node].end_composition();
        true
    }

    // What an input method shows and has not written, once for each change of it.
    fn take_composing(&mut self) -> Option<(usize, String)> {
        let node = self.fields.focused?;
        let field = &mut self.fields[node];
        let is_told = std::mem::replace(&mut field.tells_composing, !field.composing.is_empty());
        let has_news = is_told || field.tells_composing;
        has_news.then(|| (field.editing.cursor, field.composing.clone()))
    }
}
