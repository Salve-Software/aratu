//! What is on the screen, as a screen reader has it.

use aratu_shell::{Access, AccessAction, Role};

use super::Headless;
use crate::host::access;

impl Headless {
    /// Returns the visible elements in reading order, as an assistive technology gets them: also
    /// those that scroll, which have no label.
    pub fn elements(&self) -> Vec<Access> {
        access::elements()
    }

    fn labeled(&self) -> Vec<Access> {
        let mut elements = self.elements();
        elements.retain(|element| element.role != Role::Scroll);
        elements
    }

    /// Returns the visible texts and labels, in reading order.
    pub fn read(&self) -> Vec<String> {
        let elements = self.labeled().into_iter();
        let own = elements.filter(|element| !matches!(element.role, Role::NativeView(_)));
        own.map(|element| element.label).collect()
    }

    /// Returns the first visible element whose label is `label`, or else contains it. An empty field
    /// is also found by its placeholder.
    pub fn find(&self, label: &str) -> Option<Access> {
        let mut elements = self.labeled();
        let is_it = |element: &Access| element.label == label || element.hint == label;
        let has_it =
            |element: &Access| element.label.contains(label) || element.hint.contains(label);
        let exact = elements.iter().position(is_it);
        let at = exact.or_else(|| elements.iter().position(has_it))?;
        Some(elements.swap_remove(at))
    }

    /// Returns what `announce` or a toast had a screen reader say since this was last called.
    pub fn announced(&mut self) -> Vec<String> {
        access::take_announced()
    }

    pub(super) fn found(&self, label: &str) -> Access {
        let found = self.find(label);
        found.unwrap_or_else(|| panic!("no {label:?} among {:?}", self.read()))
    }

    /// Does what the element with this label offers by a name to assistive technologies.
    pub fn act(&mut self, label: &str, action: &str) {
        let found = self.find(label).unwrap_or_else(|| {
            panic!("no {label:?} among {:?}", self.read());
        });
        let index = found.actions.iter().position(|name| name == action);
        let Some(index) = index else {
            panic!("no {action:?} among {:?}", found.actions);
        };
        access::perform(found.id, AccessAction::Perform(index));
        self.flush();
    }
}

#[cfg(test)]
mod tests {
    use crate::{Headless, Role, column, row, scroll, signal, text};

    #[test]
    fn an_element_tells_which_other_one_scrolls_it() {
        let lines = || (0..40).map(|line| text(format!("Line {line}")));
        let app = Headless::new(400.0, 300.0, 1.0, move || {
            let page = scroll().flex(1.0).children(lines());
            column().fill().child(text("Title")).child(page)
        });
        let line = app.find("Line 3").expect("a line");
        let around = &app.elements()[line.scroller.expect("something that scrolls it")];
        assert_eq!(around.role, Role::Scroll);
        assert_eq!(around.frame[3], 300.0 - app.elements()[0].frame[3]);
        assert_eq!(
            app.read()[..2],
            ["Title", "Line 0"],
            "it has nothing to read"
        );
    }

    #[test]
    fn a_label_is_found_tapped_and_read_again() {
        let taps = signal(0);
        let mut app = Headless::new(400.0, 800.0, 2.0, move || {
            column()
                .fill()
                .child(text(move || format!("{} taps", taps.get())))
                .child(
                    row()
                        .padding(10.0)
                        .on_tap(move || taps.update(|taps| *taps += 1))
                        .child(text("Tap me")),
                )
        });
        assert_eq!(app.read(), ["0 taps", "Tap me"]);

        app.tap("Tap");
        app.tap("Tap");

        assert_eq!(app.read(), ["2 taps", "Tap me"]);
        assert_eq!(
            app.find("Tap me").map(|found| found.role),
            Some(Role::Button)
        );
        assert!(app.find("Nothing").is_none());
    }
}
