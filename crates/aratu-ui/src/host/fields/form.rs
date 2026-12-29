//! The fields that a phone fills in, page by page, and those that leave with a password in them.

use std::mem;

use aratu_scene::Rect;
use aratu_shell::{Autofill, FillableField, FormEvent};

use super::Fields;
use super::typing::EditOutcome;
use crate::host::Host;

struct Told {
    page: usize,
    node: Option<usize>,
    field: FillableField,
}

impl Told {
    fn is_password(&self) -> bool {
        self.field.autofill.is_password()
    }

    fn may_be_username(&self) -> bool {
        use Autofill::{Email, Phone, Username};
        matches!(self.field.autofill, Username | Email | Phone)
    }

    fn is_in(&self, fields: &[&Self]) -> bool {
        let mut fields = fields.iter();
        fields.any(|other| other.field.number == self.field.number)
    }

    fn says_the_same(&self, other: &Self) -> bool {
        let FillableField {
            number,
            autofill,
            keyboard,
            frame: _,
            text,
            is_multiline: _,
            is_enabled,
        } = &self.field;
        let other = &other.field;
        (*number, *autofill, *keyboard) == (other.number, other.autofill, other.keyboard)
            && (text, *is_enabled) == (&other.text, other.is_enabled)
    }
}

#[derive(Default)]
pub(crate) struct Form {
    told: Vec<Told>,
    earlier_name: Option<FillableField>,
    events: Vec<FormEvent>,
    revision: u64,
    order: u32,
    last_number: u32,
}

impl Form {
    pub(crate) fn has_news(&self) -> bool {
        !self.events.is_empty()
    }

    fn has_page(&self, page: usize) -> bool {
        self.told.iter().any(|told| told.page == page)
    }

    fn go_on_with(&mut self, now: Vec<Told>) {
        let mut both = self.told.iter().zip(&now);
        if self.told.len() == now.len() && both.all(|(told, now)| told.says_the_same(now)) {
            return;
        }
        let before = mem::replace(&mut self.told, now);
        let mut pages: Vec<usize> = before.iter().map(|told| told.page).collect();
        pages.sort_unstable();
        pages.dedup();
        for page in pages {
            let of_page = |told: &&Told| told.page == page;
            let was: Vec<&Told> = before.iter().filter(of_page).collect();
            let is: Vec<&Told> = self.told.iter().filter(of_page).collect();
            let gone: Vec<&Told> = was
                .iter()
                .filter(|told| !told.is_in(&is))
                .copied()
                .collect();
            if is_done(&was, &is) {
                let numbers = gone.iter().map(|told| told.field.number);
                self.events.push(FormEvent::Done(numbers.collect()));
                self.earlier_name = None;
            } else if let Some(name) = gone.iter().rfind(|told| told.may_be_username()) {
                self.earlier_name = Some(name.field.clone()).filter(|name| !name.text.is_empty());
            }
        }
        self.tell_all();
    }

    fn tell_all(&mut self) {
        let shown = self.told.iter().map(|told| told.field.clone());
        self.events.push(FormEvent::Shown(shown.collect()));
    }
}

// One that asks for another password in the place of the first is still the same form.
fn is_done(was: &[&Told], is: &[&Told]) -> bool {
    let mut passwords = was.iter().filter(|told| told.is_password()).peekable();
    let had_one = passwords.peek().is_some();
    let asks_for_one = is.iter().any(|told| told.is_password());
    had_one
        && passwords.all(|told| !told.is_in(is))
        && (!asks_for_one || was.iter().all(|told| !told.is_in(is)))
}

impl Host {
    pub(super) fn follow_form(&mut self) {
        let is_fillable = self.fields.purpose != Autofill::Off;
        let focused = self.fields.focused.filter(|_| is_fillable);
        let is_open = !self.fields.form.told.is_empty();
        if focused.is_none() && !is_open {
            return;
        }
        let (order, revision) = (self.fields.order, self.fields.revision);
        let form = &self.fields.form;
        let is_seen = |told: &Told| told.node.is_none_or(|node| self.is_field_seen(node));
        if is_open && form.order == order && form.told.iter().all(is_seen) {
            if form.revision != revision {
                self.tell_new_texts();
            }
            self.tell_new_place(focused);
        } else {
            let now = self.fields_to_fill(focused.map(|focused| self.page_of(focused)));
            self.fields.form.go_on_with(now);
        }
        (self.fields.form.order, self.fields.form.revision) = (order, revision);
    }

    fn tell_new_texts(&mut self) {
        let Fields { form, by_node, .. } = &mut self.fields;
        let mut is_any_new = false;
        for told in &mut form.told {
            let field = told.node.and_then(|node| by_node.get(&node));
            let now = field.map(|field| &field.editing.text);
            if let Some(now) = now.filter(|now| **now != told.field.text) {
                told.field.text.clone_from(now);
                is_any_new = true;
            }
        }
        if is_any_new {
            form.tell_all();
        }
    }

    fn tell_new_place(&mut self, focused: Option<usize>) {
        let Some(node) = focused else { return };
        let frame = self.frame_in_view(node);
        let form = &mut self.fields.form;
        let told = form.told.iter_mut().find(|told| told.node == Some(node));
        if let Some(told) = told.filter(|told| told.field.frame != frame) {
            told.field.frame = frame;
            let number = told.field.number;
            form.events.push(FormEvent::Moved { number, frame });
        }
    }

    pub(crate) fn take_form_events(&mut self) -> Vec<FormEvent> {
        mem::take(&mut self.fields.form.events)
    }

    pub(crate) fn has_secure_field(&self) -> bool {
        let mut fields = self.fields.by_node.values();
        fields.any(|field| field.secure)
    }

    fn is_field_seen(&self, node: usize) -> bool {
        let mut outward = self.ancestors(Some(node));
        self.fields.by_node.contains_key(&node)
            && self.is_attached(node)
            && outward.all(|node| self.is_shown(node))
    }

    fn fields_to_fill(&mut self, written_in: Option<usize>) -> Vec<Told> {
        let mut all = Vec::new();
        for (page, fields) in self.fields_by_page() {
            if written_in != Some(page) && !self.fields.form.has_page(page) {
                continue;
            }
            let purposes = self.purposes_of(fields).into_iter();
            let purposes = purposes.filter(|(_, purpose)| *purpose != Autofill::Off);
            let mut told: Vec<Told> = purposes
                .map(|(node, autofill)| Told {
                    page,
                    node: Some(node),
                    field: self.field_to_fill(node, autofill),
                })
                .collect();
            let has_name = told.iter().any(Told::may_be_username);
            let password = told.iter().find(|told| told.is_password() && !has_name);
            if let Some((name, password)) = self.fields.form.earlier_name.as_ref().zip(password) {
                let field = FillableField {
                    autofill: Autofill::Username,
                    frame: password.field.frame,
                    ..name.clone()
                };
                let node = None;
                told.insert(0, Told { page, node, field });
            }
            all.extend(told);
        }
        all
    }

    fn field_to_fill(&mut self, node: usize, autofill: Autofill) -> FillableField {
        let known = self.fields[node].number;
        let number = known.unwrap_or(self.fields.form.last_number + 1);
        self.fields.form.last_number = self.fields.form.last_number.max(number);
        self.fields[node].number = Some(number);
        let field = &self.fields[node];
        FillableField {
            number,
            autofill,
            keyboard: field.typing_for(autofill).keyboard,
            frame: self.frame_in_view(node),
            text: field.editing.text.clone(),
            is_multiline: field.multiline,
            is_enabled: !self.is_disabled(node),
        }
    }

    // A phone counts only fields that are on the screen, and a long form is scrolled.
    fn frame_in_view(&self, node: usize) -> [f32; 4] {
        let pane = self.panes.of_layer.get(self.fields[node].layer);
        let frame = self.nodes.frames[node];
        let Rect { x, y, w, h } = pane.map_or(frame, |pane| self.to_window_rect(pane, frame));
        let within = |from: f32, room: f32| from.min(room - 1.0).max(0.0);
        let (width, height, _) = self.view;
        [within(x, width), within(y, height), w.max(1.0), h.max(1.0)]
    }

    fn field_numbered(&self, number: u32) -> Option<usize> {
        let mut fields = self.fields.by_node.iter();
        let (node, _) = fields.find(|(_, field)| field.number == Some(number))?;
        Some(*node)
    }

    pub(crate) fn is_secret_numbered(&self, number: u32) -> bool {
        let node = self.field_numbered(number);
        node.is_none_or(|node| self.fields[node].secure)
    }

    pub(super) fn fill_in(&mut self, number: u32, text: &str) -> EditOutcome {
        let node = self.field_numbered(number);
        let target = node.map(|node| self.node_ref(node));
        target.map_or_else(EditOutcome::default, |target| {
            self.replace_text(target, text)
        })
    }

    pub(super) fn focus_numbered(&mut self, number: u32) {
        if let Some(node) = self.field_numbered(number)
            && !self.takes_no_fingers(node)
        {
            self.focus_field(node);
        }
    }
}
