//! Looks at a screen on other phones, and at its end on each.

use crate::exploration::{Exploration, Reached};
use crate::phone::Phone;
use crate::session::Way;
use crate::step::Step;

pub(crate) const OTHER_PHONES: [Phone; 7] = [
    Phone::Dark,
    Phone::Small,
    Phone::OnItsSide,
    Phone::LargeText,
    Phone::SmallWithLargeText,
    Phone::SmallWithBoldText,
    Phone::MoreContrast,
];

impl Exploration {
    pub(crate) fn look_on_phones(&mut self, way: &Way) -> Reached<()> {
        self.look_after_restart(way)?;
        let Some(mut session) = self.follow(way)? else {
            return Ok(());
        };
        let there = session.way.clone();
        for phone in std::iter::once(Phone::Usual).chain(OTHER_PHONES) {
            if phone != Phone::Usual {
                session.way = there.clone();
                self.take(&mut session, &Step::Take(phone))?;
            }
            let screen = self.read(&mut session)?;
            let is_covered = phone == Phone::MoreContrast && screen.has_material();
            let has_colors = is_covered || matches!(phone, Phone::Usual | Phone::Dark);
            self.judge(&mut session, &screen, phone, has_colors)?;
            if phone == Phone::SmallWithLargeText {
                self.add_to_sheet(&mut session)?;
            }
            self.look_at_end(&mut session, phone, &screen)?;
        }
        Ok(())
    }
}
