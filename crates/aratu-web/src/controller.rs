//! What an app tells a page, which has a web view only while it is on the screen.

use std::time::{Duration, Instant};

use aratu_ui::ReplySender;

use crate::{Error, platform};

const RESTORE_PAUSE: Duration = Duration::from_secs(10);

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Source {
    Url(String),
    Html(String),
}

#[derive(Debug)]
#[cfg_attr(
    not(any(target_vendor = "apple", target_os = "android", test)),
    expect(dead_code, reason = "no page is shown there")
)]
pub(crate) enum Command {
    Load(Source),
    Back,
    Forward,
    Reload,
    Stop,
    FollowScroll,
    Evaluate(String, ReplySender<Result<String, Error>>),
}

pub(crate) trait Execute {
    fn execute(&self, command: Command);
}

// A page has a web view only while it is on the screen. Commands wait for one, and a new one loads
// what the last one showed.
pub(crate) struct Controller<V = platform::WebView> {
    web_view: Option<V>,
    queue: Vec<Command>,
    source: Option<Source>,
    restored_at: Option<Instant>,
    is_lost: bool,
    follows_scroll: bool,
}

impl<V> Default for Controller<V> {
    fn default() -> Self {
        Self {
            web_view: None,
            queue: Vec::new(),
            source: None,
            restored_at: None,
            is_lost: false,
            follows_scroll: false,
        }
    }
}

impl<V: Execute> Controller<V> {
    pub(crate) fn execute(&mut self, command: Command) {
        let is_retry = self.is_lost && matches!(command, Command::Reload);
        let command = match self.source.clone().filter(|_| is_retry) {
            Some(source) => Command::Load(source),
            None => command,
        };
        if let Command::Load(source) = &command {
            self.source = Some(source.clone());
            self.is_lost = false;
        }
        match &self.web_view {
            Some(web_view) => web_view.execute(command),
            None => self.queue.push(command),
        }
    }

    #[cfg_attr(
        not(any(target_vendor = "apple", target_os = "android")),
        expect(dead_code, reason = "this platform has no web view")
    )]
    pub(crate) fn attach(&mut self, web_view: V) {
        if self.follows_scroll {
            web_view.execute(Command::FollowScroll);
        }
        let has_load = self
            .queue
            .iter()
            .any(|command| matches!(command, Command::Load(_)));
        if !has_load && let Some(source) = self.source.clone() {
            web_view.execute(Command::Load(source));
        }
        for command in self.queue.drain(..) {
            web_view.execute(command);
        }
        self.web_view = Some(web_view);
    }

    #[cfg_attr(
        not(any(target_vendor = "apple", target_os = "android")),
        expect(dead_code, reason = "this platform has no web view")
    )]
    pub(crate) fn detach(&mut self) {
        self.web_view = None;
    }

    // A page that keeps ending is left empty until it is told to reload.
    pub(crate) fn restore(&mut self, now: Instant) {
        let last = self.restored_at.replace(now);
        self.is_lost = true;
        if last.is_none_or(|last| now.saturating_duration_since(last) > RESTORE_PAUSE) {
            self.execute(Command::Reload);
        }
    }

    pub(crate) fn follow_scroll(&mut self) {
        let was_followed = std::mem::replace(&mut self.follows_scroll, true);
        if let Some(web_view) = self.web_view.as_ref().filter(|_| !was_followed) {
            web_view.execute(Command::FollowScroll);
        }
    }

    pub(crate) fn follow(&mut self, url: &str) {
        if url.contains("://") {
            self.source = Some(Source::Url(url.to_owned()));
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;

    #[derive(Clone, Default)]
    struct Recorded(Rc<RefCell<Vec<String>>>);

    impl Execute for Recorded {
        fn execute(&self, command: Command) {
            let told = match command {
                Command::Load(Source::Url(url)) => url,
                Command::Load(Source::Html(html)) => html,
                other => format!("{other:?}"),
            };
            self.0.borrow_mut().push(told);
        }
    }

    impl Recorded {
        fn shown_by(controller: &mut Controller<Self>) -> Vec<String> {
            let view = Self::default();
            controller.attach(view.clone());
            view.0.take()
        }
    }

    fn url(url: &str) -> Command {
        Command::Load(Source::Url(url.into()))
    }

    #[test]
    fn what_a_page_is_told_before_it_is_shown_happens_in_order() {
        let mut controller = Controller::default();
        for command in [url("https://a.example"), Command::Reload, Command::Back] {
            controller.execute(command);
        }
        let told = Recorded::shown_by(&mut controller);
        assert_eq!(told, ["https://a.example", "Reload", "Back"]);
        assert!(controller.queue.is_empty());
    }

    #[test]
    fn a_page_that_is_shown_again_is_where_it_was() {
        let mut controller = Controller::default();
        controller.execute(url("https://a.example"));
        Recorded::shown_by(&mut controller);
        controller.follow("https://a.example/news");
        controller.detach();
        assert_eq!(
            Recorded::shown_by(&mut controller),
            ["https://a.example/news"]
        );

        controller.detach();
        controller.execute(url("https://b.example"));
        let told = Recorded::shown_by(&mut controller);
        assert_eq!(
            told,
            ["https://b.example"],
            "and not the last one before it"
        );
    }

    #[test]
    fn a_page_made_of_text_is_not_lost_for_its_address_without_a_place() {
        let mut controller = Controller::default();
        controller.execute(Command::Load(Source::Html("<h1>Tides</h1>".into())));
        Recorded::shown_by(&mut controller);
        controller.follow("about:blank");
        controller.detach();
        assert_eq!(Recorded::shown_by(&mut controller), ["<h1>Tides</h1>"]);
    }

    #[test]
    fn a_page_that_the_system_ended_comes_back_unless_it_keeps_ending() {
        let view = Recorded::default();
        let mut controller = Controller::default();
        controller.execute(Command::Load(Source::Html("<h1>Tides</h1>".into())));
        controller.attach(view.clone());
        view.0.take();
        let start = Instant::now();
        controller.restore(start);
        assert_eq!(view.0.take(), ["<h1>Tides</h1>"]);
        controller.restore(start + Duration::from_secs(2));
        assert!(view.0.take().is_empty(), "it would go on forever");
        controller.execute(Command::Reload);
        assert_eq!(view.0.take(), ["<h1>Tides</h1>"], "not an empty page");
        controller.execute(Command::Reload);
        assert_eq!(view.0.take(), ["Reload"]);
        controller.restore(start + Duration::from_mins(1));
        assert_eq!(view.0.take(), ["<h1>Tides</h1>"]);
    }

    #[test]
    fn a_page_is_asked_how_far_it_is_scrolled_only_if_someone_wants_to_know() {
        let mut controller = Controller::default();
        controller.execute(url("https://a.example"));
        assert_eq!(Recorded::shown_by(&mut controller), ["https://a.example"]);
        controller.detach();
        controller.follow_scroll();
        controller.follow_scroll();
        let told = Recorded::shown_by(&mut controller);
        assert_eq!(told, ["FollowScroll", "https://a.example"]);
        let view = Recorded::default();
        controller.attach(view.clone());
        assert_eq!(view.0.take().len(), 2, "each view is asked");
        controller.follow_scroll();
        assert!(view.0.take().is_empty(), "and only once");
    }
}
