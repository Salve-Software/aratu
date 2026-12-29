//! What is gone after the system ended the app out of sight and its user opens it again.

use aratu_ui::Role;

use crate::exploration::{Exploration, Reached};
use crate::finding::{Finding, Rule};
use crate::phone::Phone;
use crate::report::{Found, Proof};
use crate::screen::Screen;
use crate::session::Way;
use crate::step::Step;

impl Exploration {
    pub(crate) fn look_after_restart(&mut self, way: &Way) -> Reached<()> {
        let Some(mut session) = self.follow(way)? else {
            return Ok(());
        };
        let before = self.read(&mut session)?;
        self.take(&mut session, &Step::Restart)?;
        let after = self.read(&mut session)?;
        if let Some((finding, label)) = find_lost(&before, &after) {
            let way = session.way.clone();
            self.note(Found::new(finding, Phone::Usual, way, Proof::Lost(label)));
        }
        self.judge(&mut session, &after, Phone::Usual, true)
    }
}

fn lost_place(before: &Screen, after: &Screen) -> Option<(Finding, String)> {
    let is_lost = before.is_over_another && !after.is_over_another && !before.has_overlay();
    if !is_lost {
        return None;
    }
    let header = before.read.iter().find(|it| it.role == Role::Header)?;
    let at = before.elements.iter().position(|it| it.id == header.id)?;
    let name = before.name(at);
    let finding = before.finding(
        Rule::NotRestored,
        (at, before.window),
        format!(
            "after the system ended the app out of sight, it opens on another screen than {name}"
        ),
        "keep the open screens: `Stack::saved(\"screens\", …)` in place of `Stack::new(…)`",
    );
    Some((finding, header.label.clone()))
}

// Only of a field for a longer text, which nobody writes twice.
fn lost_words(before: &Screen, after: &Screen) -> Option<(Finding, String)> {
    let field_at = |line| {
        let mut fields = after.controls().filter(|(_, it, _)| it.field.is_some());
        fields.find(|(at, ..)| after.source(*at) == line)
    };
    before.controls().find_map(|(at, access, _)| {
        access
            .field
            .filter(|field| field.multiline && !field.secure)?;
        let (_, now, seen) = field_at(before.source(at))?;
        let is_lost = !access.value.trim().is_empty() && now.value.is_empty();
        is_lost.then(|| {
            let name = before.name(at);
            let finding = before.finding(
                Rule::NotRestored,
                (at, seen),
                format!(
                    "what was written in {name} is gone after the system ended the app out of sight"
                ),
                "keep it: `saved(\"draft\", String::new())` in place of `signal(String::new())`, or for a \
                 `rich_area` `Editor::of(saved(\"draft\", RichText::new()))`",
            );
            (finding, access.value.clone())
        })
    })
}

pub(crate) fn find_lost(before: &Screen, after: &Screen) -> Option<(Finding, String)> {
    lost_place(before, after).or_else(|| lost_words(before, after))
}
