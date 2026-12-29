//! What an app shows while its server is late, and once it failed or had nothing.

use aratu_ui::{Rect, net};

use crate::conditions::Conditions;
use crate::early::{Asked, Texts, find_early};
use crate::exploration::{Exploration, Reached, Task};
use crate::finding::{Finding, Place, Rule};
use crate::phone::Phone;
use crate::report::{Found, Proof};
use crate::screen::Screen;
use crate::session::{Session, Way};
use crate::shape::{Shape, shape_of};
use crate::step::Step;

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Snapshot {
    shape: Shape,
    words: Vec<String>,
}

impl Snapshot {
    pub(crate) fn of(screen: &Screen) -> Self {
        let words = screen
            .read
            .iter()
            .map(|it| format!("{} {}", it.label, it.value));
        Self {
            shape: shape_of(screen),
            words: words.collect(),
        }
    }
}

fn without_query(address: &str) -> &str {
    address.split(['?', '#']).next().unwrap_or(address)
}

impl Exploration {
    pub(crate) fn hear_requests(&mut self, session: &Session) {
        for (request, is_awaited) in net::take_asked_and_awaited() {
            self.map.uses_network = true;
            let address = without_query(&request.url).to_owned();
            let is_of_server = address.starts_with("http");
            if !self.asked.insert(address) {
                continue;
            }
            if !net::has_responder() {
                if is_of_server {
                    self.tell_of_no_server(session, &request.url);
                }
            } else if is_awaited {
                let way = session.way.clone();
                self.tasks.push_back(Task::Server(way, request));
            }
        }
    }

    fn tell_of_no_server(&mut self, session: &Session, address: &str) {
        let finding = Finding {
            rule: Rule::NoServer,
            problem: format!(
                "the app asks {address}, and no answer is given here, so that only what it shows \
                 without a network was looked at"
            ),
            help:
                "answer for the server: `explore(|| { net::respond_with(|request| …); run() })`, \
                   as in the other tests"
                    .into(),
            frame: Rect::default(),
            place: Some(self.caller.clone()),
        };
        let way = session.way.clone();
        self.note(Found::new(finding, Phone::Usual, way, Proof::Nothing));
    }

    fn look_under(&mut self, way: &Way) -> Reached<Option<(Session, Screen, Snapshot)>> {
        let Some(mut session) = self.follow(way)? else {
            return Ok(None);
        };
        let screen = self.read(&mut session)?;
        self.judge(&mut session, &screen, Phone::Usual, true)?;
        let snapshot = Snapshot::of(&screen);
        Ok(Some((session, screen, snapshot)))
    }

    pub(crate) fn try_server(&mut self, way: &Way, request: &net::Request) -> Reached<()> {
        let answer = net::ask_responder(request).and_then(Result::ok);
        let empty = answer.and_then(|answer| Conditions::empty_as(&answer.body));
        let Some((_, with_answer, good)) = self.look_under(way)? else {
            return Ok(());
        };
        let late = way.turned(Conditions::LateFailure);
        let mut before_answer = None;
        if let Some((mut session, screen, waiting)) = self.look_under(&late)? {
            self.take(&mut session, &Step::Settle)?;
            let after = self.read(&mut session)?;
            self.judge(&mut session, &after, Phone::Usual, true)?;
            let is_silent = Snapshot::of(&after) == waiting && waiting != good;
            if is_silent {
                let finding = silent(&screen, without_query(&request.url));
                self.note(Found::new(finding, Phone::Usual, late, Proof::Silent));
            }
            before_answer = Some(screen);
        }
        self.look_under(&way.turned(Conditions::ServerError))?;
        let Some(empty) = empty else {
            return Ok(());
        };
        let without = self.look_under(&way.turned(empty))?;
        if let (Some(waiting), Some((_, without, _))) = (before_answer, without) {
            let [nothing, something] = [&without, &with_answer].map(Texts::of);
            let asked = Asked::Server(without_query(&request.url));
            if let Some((finding, text)) = find_early(&waiting, &nothing, &something, &asked) {
                let slow = way.turned(Conditions::SlowServer);
                self.note(Found::new(finding, Phone::Usual, slow, Proof::Early(text)));
            }
        }
        Ok(())
    }
}

fn silent(screen: &Screen, address: &str) -> Finding {
    let last = screen.texts().last();
    let place = last.and_then(|(at, ..)| screen.source(at)).map(Place::from);
    Finding {
        rule: Rule::SilentServer,
        problem: format!(
            "when {address} cannot be reached, this goes on as if it still waited, and nobody is told"
        ),
        help: "show what failed, with a button to try again: `aratu docs server` has code for it"
            .into(),
        frame: screen.window,
        place,
    }
}
