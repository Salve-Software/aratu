//! What an app tells a page, which has a web view only while it is on the screen.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use aratu_ui::ReplySender;
use aratu_ui::net::Request;

use crate::address::{Place, has_host};
use crate::rules::Rules;
use crate::source::Source;
use crate::{Error, platform};

const RESTORE_PAUSE: Duration = Duration::from_secs(10);
const MOST_REMEMBERED: usize = 4;

pub(crate) type Handler = Rc<RefCell<dyn FnMut(&str)>>;

#[derive(Clone, Debug)]
pub(crate) struct Listener {
    pub(crate) number: usize,
    pub(crate) name: String,
    pub(crate) sites: Rc<[Place]>,
}

#[derive(Debug)]
pub(crate) enum Command {
    Load(Source),
    GoTo(String),
    Back,
    Forward,
    Reload,
    Stop,
    FollowScroll,
    Listen(Listener),
    Evaluate(String, ReplySender<Result<String, Error>>),
}

pub(crate) trait Execute {
    fn execute(&self, command: Command);

    // WebKit asks the server of its address for a text that it is to load again.
    fn loses_texts(&self) -> bool {
        false
    }
}

// A page has a web view only while it is on the screen. Commands wait for one, and a new one loads
// what the last one showed.
#[derive(Default)]
pub(crate) struct Controller {
    web_view: Option<Box<dyn Execute>>,
    queue: Vec<Command>,
    source: Option<Source>,
    asked: Vec<Source>,
    restored_at: Option<Instant>,
    is_lost: bool,
    pub(crate) awaits_page: bool,
    follows_scroll: bool,
    listeners: Vec<(Listener, Handler)>,
    stop_handlers: Vec<Handler>,
    pub(crate) rules: Rules,
    pub(crate) store: Option<platform::Store>,
}

impl Controller {
    pub(crate) fn execute(&mut self, command: Command) {
        let command = match command {
            Command::Load(source) => match self.place_shown(&source) {
                Some(place) => Command::GoTo(place.to_owned()),
                None => Command::Load(source),
            },
            command => command,
        };
        let is_text = self.source.as_ref().is_some_and(Source::is_text);
        let web_view = self.web_view.as_ref().filter(|_| is_text);
        let loses_text = web_view.is_some_and(|web_view| web_view.loses_texts());
        let is_retry = (self.is_lost || loses_text) && matches!(command, Command::Reload);
        let command = match self.source.clone().filter(|_| is_retry) {
            Some(source) => Command::Load(source),
            None => command,
        };
        if let Command::Load(source) = &command {
            if let Some(address) = source.address() {
                self.rules.allow(address);
                self.asked.retain(|asked| !asked.shows(address));
                self.asked.push(source.clone());
                let forgotten = self.asked.len().saturating_sub(MOST_REMEMBERED);
                self.asked.drain(..forgotten);
            }
            self.source = Some(source.clone());
            self.is_lost = false;
        }
        match &self.web_view {
            Some(web_view) => web_view.execute(command),
            None => self.queue.push(command),
        }
    }

    pub(crate) fn place_shown<'a>(&self, source: &'a Source) -> Option<&'a str> {
        let is_page_there = self.web_view.is_some() && !self.awaits_page;
        source.place_in(self.source.as_ref().filter(|_| is_page_there)?)
    }

    pub(crate) fn attach(&mut self, web_view: impl Execute + 'static) {
        if self.follows_scroll {
            web_view.execute(Command::FollowScroll);
        }
        for (listener, _) in &self.listeners {
            web_view.execute(Command::Listen(listener.clone()));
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
        self.web_view = Some(Box::new(web_view));
    }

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

    // A page may also be back at what the app asked for before, with its headers or as a text, such as when
    // the next one did not come.
    pub(crate) fn follow(&mut self, url: &str) {
        if has_host(url) {
            let asked = self.asked.iter().find(|asked| asked.shows(url));
            let found = || Source::Request(Request::get(url));
            self.source = Some(asked.cloned().unwrap_or_else(found));
        }
    }

    pub(crate) fn has_listener(&self, name: &str) -> bool {
        self.listeners.iter().any(|(own, _)| own.name == name)
    }

    pub(crate) fn add_listener(&mut self, name: &str, sites: Vec<Place>, handler: Handler) {
        let listener = Listener {
            number: self.listeners.len(),
            name: name.to_owned(),
            sites: sites.into(),
        };
        if let Some(web_view) = &self.web_view {
            web_view.execute(Command::Listen(listener.clone()));
        }
        self.listeners.push((listener, handler));
    }

    pub(crate) fn message_handler(&self, number: usize) -> Option<Handler> {
        self.listeners
            .get(number)
            .map(|(_, handler)| Rc::clone(handler))
    }

    pub(crate) fn add_stop_handler(&mut self, handler: Handler) {
        self.stop_handlers.push(handler);
    }

    pub(crate) fn stop_handler(&self, rule: usize) -> Option<Handler> {
        self.stop_handlers.get(rule).cloned()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, Default)]
    struct Recorded(Rc<RefCell<Vec<String>>>, bool);

    impl Execute for Recorded {
        fn execute(&self, command: Command) {
            let told = match command {
                Command::Load(Source::Request(request)) => {
                    let Request {
                        method,
                        url,
                        headers,
                        ..
                    } = request;
                    let headers: String =
                        headers.into_iter().map(|(_, value)| value + " ").collect();
                    format!("{} {url} {headers}", method.name())
                        .trim_end()
                        .to_owned()
                }
                Command::Load(Source::Html { html, .. }) => html.to_string(),
                Command::Listen(listener) => format!("Listen {}", listener.name),
                other => format!("{other:?}"),
            };
            self.0.borrow_mut().push(told);
        }

        fn loses_texts(&self) -> bool {
            self.1
        }
    }

    impl Recorded {
        fn shown_by(controller: &mut Controller) -> Vec<String> {
            let view = Self::default();
            controller.attach(view.clone());
            view.0.take()
        }
    }

    fn url(url: &str) -> Command {
        Command::Load(Source::Request(url.into()))
    }

    fn html(html: &str, address: Option<&str>) -> Command {
        Command::Load(Source::text(html.into(), address.map(str::to_owned)))
    }

    #[test]
    fn what_a_page_is_told_before_it_is_shown_happens_in_order() {
        let mut controller = Controller::default();
        for command in [url("https://a.example"), Command::Reload, Command::Back] {
            controller.execute(command);
        }
        let told = Recorded::shown_by(&mut controller);
        assert_eq!(told, ["GET https://a.example", "Reload", "Back"]);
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
            ["GET https://a.example/news"]
        );

        controller.detach();
        controller.execute(url("https://b.example"));
        let told = Recorded::shown_by(&mut controller);
        assert_eq!(
            told,
            ["GET https://b.example"],
            "and not the last one before it"
        );
    }

    #[test]
    fn a_page_that_is_shown_again_is_asked_with_its_headers() {
        let mut controller = Controller::default();
        let request = Request::get("https://a.example").header("Authorization", "Bearer 7");
        controller.execute(Command::Load(Source::Request(request)));
        Recorded::shown_by(&mut controller);
        controller.follow("https://a.example/");
        controller.detach();
        let told = Recorded::shown_by(&mut controller);
        assert_eq!(told, ["GET https://a.example Bearer 7"]);
        controller.follow("https://a.example/news");
        controller.detach();
        let told = Recorded::shown_by(&mut controller);
        assert_eq!(
            told,
            ["GET https://a.example/news"],
            "they were for one page"
        );
    }

    #[test]
    fn an_address_with_a_place_leads_within_the_page_that_is_there() {
        let view = Recorded::default();
        let mut controller = Controller::default();
        let request = Request::get("https://a.example/help").header("Authorization", "Bearer 7");
        controller.execute(Command::Load(Source::Request(request)));
        controller.attach(view.clone());
        view.0.take();
        let place = "https://a.example/help#low";
        controller.execute(url(place));
        assert_eq!(view.0.take(), [format!("GoTo({place:?})")]);
        controller.detach();
        let told = Recorded::shown_by(&mut controller);
        assert_eq!(told, ["GET https://a.example/help Bearer 7"]);
        controller.awaits_page = true;
        controller.execute(url(place));
        assert_eq!(
            controller.source.as_ref().and_then(Source::address),
            Some(place),
            "it is not there yet"
        );
    }

    #[test]
    fn a_form_is_not_sent_twice() {
        let mut controller = Controller::default();
        let form = Request::post("https://bank.example/check", "").form([("card", "7")]);
        controller.execute(Command::Load(Source::Request(form)));
        let kind = "application/x-www-form-urlencoded";
        let told = Recorded::shown_by(&mut controller);
        assert_eq!(told, [format!("POST https://bank.example/check {kind}")]);
        controller.follow("https://bank.example/check");
        controller.detach();
        let told = Recorded::shown_by(&mut controller);
        assert_eq!(told, ["GET https://bank.example/check"]);
    }

    #[test]
    fn a_page_made_of_text_is_not_lost_for_its_address() {
        for (address, url) in [
            (None, "about:blank"),
            (
                Some("https://tides.example/help"),
                "https://tides.example/help#low",
            ),
        ] {
            let mut controller = Controller::default();
            controller.execute(html("<h1>Tides</h1>", address));
            Recorded::shown_by(&mut controller);
            controller.follow(url);
            controller.detach();
            assert_eq!(Recorded::shown_by(&mut controller), ["<h1>Tides</h1>"]);
        }
    }

    #[test]
    fn a_page_of_text_is_there_still_if_the_next_one_does_not_come() {
        let address = "https://tides.example/help";
        let mut controller = Controller::default();
        controller.execute(html("<h1>Tides</h1>", Some(address)));
        Recorded::shown_by(&mut controller);
        for _ in 0..2 {
            controller.follow(address);
            controller.execute(url("https://boats.example"));
            controller.follow("https://boats.example");
        }
        controller.follow(address);
        controller.detach();
        assert_eq!(Recorded::shown_by(&mut controller), ["<h1>Tides</h1>"]);
    }

    #[test]
    fn a_late_word_of_the_last_page_takes_nothing_from_the_next_one() {
        let mut controller = Controller::default();
        controller.execute(url("https://a.example"));
        Recorded::shown_by(&mut controller);
        let request = Request::get("https://b.example").header("Authorization", "Bearer 7");
        controller.execute(Command::Load(Source::Request(request)));
        controller.follow("https://a.example");
        controller.follow("https://b.example");
        controller.detach();
        let told = Recorded::shown_by(&mut controller);
        assert_eq!(told, ["GET https://b.example Bearer 7"]);
    }

    #[test]
    fn what_was_asked_long_ago_is_forgotten() {
        let mut controller = Controller::default();
        for number in 0..9 {
            controller.execute(url(&format!("https://a.example/{number}")));
        }
        assert_eq!(controller.asked.len(), MOST_REMEMBERED);
        assert!(controller.asked[3].shows("https://a.example/8"));
    }

    #[test]
    fn a_text_is_loaded_again_by_who_would_ask_its_server() {
        for (loses_texts, told) in [(true, "<h1>Tides</h1>"), (false, "Reload")] {
            let view = Recorded(Rc::default(), loses_texts);
            let mut controller = Controller::default();
            controller.execute(html("<h1>Tides</h1>", Some("https://tides.example")));
            controller.attach(view.clone());
            view.0.take();
            controller.execute(Command::Reload);
            assert_eq!(view.0.take(), [told]);
            controller.follow("https://tides.example/low");
            controller.execute(Command::Reload);
            assert_eq!(view.0.take(), ["Reload"], "a page of the server");
        }
    }

    #[test]
    fn a_page_that_the_system_ended_comes_back_unless_it_keeps_ending() {
        let view = Recorded::default();
        let mut controller = Controller::default();
        controller.execute(html("<h1>Tides</h1>", None));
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
        assert_eq!(
            Recorded::shown_by(&mut controller),
            ["GET https://a.example"]
        );
        controller.detach();
        controller.follow_scroll();
        controller.follow_scroll();
        let told = Recorded::shown_by(&mut controller);
        assert_eq!(told, ["FollowScroll", "GET https://a.example"]);
        let view = Recorded::default();
        controller.attach(view.clone());
        assert_eq!(view.0.take().len(), 2, "each view is asked");
        controller.follow_scroll();
        assert!(view.0.take().is_empty(), "and only once");
    }

    #[test]
    fn each_view_hears_what_a_page_says_from_its_first_line_on() {
        let mut controller = Controller::default();
        controller.execute(url("https://a.example"));
        controller.add_listener("app", Vec::new(), Rc::new(RefCell::new(|_: &str| {})));
        for _ in 0..2 {
            let told = Recorded::shown_by(&mut controller);
            assert_eq!(told, ["Listen app", "GET https://a.example"]);
            controller.detach();
        }
        assert!(controller.has_listener("app") && !controller.has_listener("other"));
    }

    #[test]
    fn what_an_app_loads_is_free_of_its_rules() {
        let mut controller = Controller::default();
        controller
            .rules
            .stay_within(vec![Place::read("https://pay.example").expect("a place")]);
        assert_eq!(
            controller.rules.rule_against("https://shop.example/pay"),
            Some(0)
        );
        controller.execute(url("https://shop.example/pay"));
        assert_eq!(
            controller
                .rules
                .rule_against("https://shop.example/pay#now"),
            None
        );
        assert_eq!(
            controller.rules.rule_against("https://shop.example/"),
            Some(0)
        );
    }
}
