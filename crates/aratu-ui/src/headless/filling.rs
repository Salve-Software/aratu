//! The phone offers to save a password.

use aratu_shell::{Autofill, FillableField, FormEvent};

use super::Headless;
use super::device::on_test_phone;

#[derive(Default)]
struct FormOfPhone {
    fields: Vec<FillableField>,
    offered: Option<(String, String)>,
}

impl FormOfPhone {
    fn text_of(&self, wanted: Autofill, left: &[u32]) -> Option<String> {
        let mut fields = self.fields.iter();
        let is_wanted = |field: &&FillableField| field.autofill == wanted;
        let field = fields.find(|field| is_wanted(field) && left.contains(&field.number))?;
        Some(field.text.clone()).filter(|text| !text.is_empty())
    }

    fn hear(&mut self, event: FormEvent) {
        match event {
            FormEvent::Shown(fields) => self.fields = fields,
            FormEvent::Moved { number, frame } => {
                let mut fields = self.fields.iter_mut();
                if let Some(field) = fields.find(|field| field.number == number) {
                    field.frame = frame;
                }
            }
            FormEvent::Done(left) => {
                let new = self.text_of(Autofill::NewPassword, &left);
                let password = new.or_else(|| self.text_of(Autofill::Password, &left));
                let both = self.text_of(Autofill::Username, &left).zip(password);
                self.offered = both.or(self.offered.take());
            }
        }
    }
}

pub(crate) fn hear(events: Vec<FormEvent>) {
    if !events.is_empty() {
        on_test_phone(|form: &mut FormOfPhone| {
            for event in events {
                form.hear(event);
            }
        });
    }
}

#[cfg(test)]
pub(crate) fn frames() -> Vec<[f32; 4]> {
    on_test_phone(|form: &mut FormOfPhone| {
        let fields = form.fields.iter();
        fields.map(|field| field.frame).collect()
    })
}

impl Headless {
    /// Returns the user name and the password that the phone last offered to save. It does as fields for both
    /// leave the screen with a text in them.
    pub fn offered_password(&self) -> Option<(String, String)> {
        on_test_phone(|form: &mut FormOfPhone| form.offered.clone())
    }
}
