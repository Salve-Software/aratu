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

    /// Returns the visible texts and labels, in reading order. What is tapped as a whole, such as a
    /// row, is one label with all of its texts.
    pub fn read(&self) -> Vec<String> {
        let elements = self.labeled().into_iter();
        let own = elements.filter(|element| !matches!(element.role, Role::NativeView(_)));
        own.map(|element| element.label).collect()
    }

    /// Returns the first visible element whose label is `label`, or else contains it. An empty field
    /// is also found by its placeholder.
    pub fn find(&self, label: &str) -> Option<Access> {
        self.find_where(label, |_| true)
    }

    /// As `find`, for what `increase` and `decrease` change: a row may have the name of its stepper.
    #[doc(hidden)]
    pub fn find_adjustable(&self, label: &str) -> Option<Access> {
        self.find_where(label, |element| element.state.adjustable)
    }

    /// As `find`, for what `act` does.
    #[doc(hidden)]
    pub fn find_with_action(&self, label: &str, action: &str) -> Option<Access> {
        self.find_where(label, |element| {
            element.actions.iter().any(|name| name == action)
        })
    }

    fn find_where(&self, label: &str, is_wanted: impl Fn(&Access) -> bool) -> Option<Access> {
        let mut elements = self.labeled();
        elements.retain(is_wanted);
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

    #[track_caller]
    pub(super) fn found(&self, label: &str) -> Access {
        match self.find(label) {
            Some(found) => found,
            None => panic!("{}", self.why_not_found(label)),
        }
    }

    /// Does what the element with this label offers by a name to assistive technologies.
    #[track_caller]
    pub fn act(&mut self, label: &str, action: &str) {
        let found = self.find_with_action(label, action);
        let Access { id, actions, .. } = found.unwrap_or_else(|| self.found(label));
        let index = actions.iter().position(|name| name == action);
        let Some(index) = index else {
            panic!(
                "{label:?} has no action {action:?} among {actions:?}, which \
                 `accessibility_action` gives an element"
            );
        };
        access::perform(id, AccessAction::Perform(index));
        self.flush();
    }

    /// Increases the value of the element with this label by one step, as a screen reader does with a
    /// slider: it calls `on_accessibility_step`.
    #[track_caller]
    pub fn increase(&mut self, label: &str) {
        self.adjust(label, true);
    }

    /// Decreases the value of the element with this label by one step, as a screen reader does.
    #[track_caller]
    pub fn decrease(&mut self, label: &str) {
        self.adjust(label, false);
    }

    #[track_caller]
    fn adjust(&mut self, label: &str, is_up: bool) {
        let found = self.find_adjustable(label);
        let Access { id, state, .. } = found.unwrap_or_else(|| self.found(label));
        assert!(
            state.adjustable,
            "{label:?} has no steps for a screen reader: `on_accessibility_step` gives them to an \
             element, and a `slider` has them"
        );
        assert!(
            !state.disabled,
            "{label:?} is disabled, and has no steps now"
        );
        access::perform(id, AccessAction::Adjust(is_up));
        self.flush();
    }
}

#[cfg(test)]
mod tests {
    use crate::{Headless, Role, column, row, scroll, signal, text};

    fn volume(is_off: bool) -> Headless {
        let level = signal(5);
        let step = move |is_up| level.update(|level| *level += if is_up { 1 } else { -1 });
        Headless::new(400.0, 300.0, 1.0, move || {
            let slider = row().size(200.0, 40.0).accessibility_label("Volume");
            let slider = slider.accessibility_value(move || level.get().to_string());
            let slider = slider.accessibility_disabled(move || is_off);
            column()
                .child(text("Sound"))
                .child(slider.on_accessibility_step(step))
        })
    }

    #[test]
    fn a_value_goes_up_and_down_by_the_steps_of_a_screen_reader() {
        let mut app = volume(false);
        let value = |app: &Headless| app.find("Volume").map(|slider| slider.value);
        app.increase("Volume");
        app.increase("Volume");
        assert_eq!(value(&app).as_deref(), Some("7"));
        app.decrease("Volume");
        assert_eq!(value(&app).as_deref(), Some("6"));
    }

    #[test]
    fn what_has_the_steps_or_the_action_is_found_among_others_of_its_name() {
        let (level, is_kept) = (signal(5), signal(false));
        let mut app = Headless::new(400.0, 300.0, 1.0, move || {
            let step = move |is_up| level.update(|level| *level += if is_up { 1 } else { -1 });
            let stepper = row().size(200.0, 40.0).accessibility_label("Volume");
            let keep = move || is_kept.set(true);
            let menu = row().size(200.0, 40.0).accessibility_label("Volume");
            column()
                .child(text("Volume"))
                .child(stepper.on_accessibility_step(step))
                .child(menu.accessibility_action("Keep", keep))
        });
        app.increase("Volume");
        app.act("Volume", "Keep");
        assert_eq!((level.get(), is_kept.get()), (6, true));
    }

    #[test]
    #[should_panic(
        expected = "\"Sound\" has no steps for a screen reader: `on_accessibility_step`"
    )]
    fn an_element_with_no_steps_is_told() {
        volume(false).increase("Sound");
    }

    #[test]
    #[should_panic(expected = "\"Volume\" is disabled")]
    fn an_element_that_is_disabled_takes_no_step() {
        volume(true).decrease("Volume");
    }

    #[test]
    #[should_panic(expected = "\"Sound\" has no action \"Mute\" among []")]
    fn an_action_that_is_not_offered_is_told() {
        volume(false).act("Sound", "Mute");
    }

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
