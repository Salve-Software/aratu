//! What an activity and its app share: the events that wait for the app, and the window.

use std::cell::RefCell;
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use jni::objects::JObject;
use jni::refs::Global;

use crate::events::{ActivityEvent, Event, WindowEvent};
use crate::wakes::Bell;
use crate::window::Window;

const LONGEST_SAVE: Duration = Duration::from_secs(1);

/// What the system tells of the display and of what the user likes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Configuration {
    pub display_scale: f32,
    pub is_dark: bool,
    pub font_scale: f32,
}

impl Default for Configuration {
    fn default() -> Self {
        Self {
            display_scale: 1.0,
            is_dark: false,
            font_scale: 1.0,
        }
    }
}

type ShowFrame = Arc<dyn Fn(Option<Instant>) + Send + Sync>;
type LetGo = Arc<dyn Fn() + Send + Sync>;

#[derive(Default)]
struct News {
    events: Vec<Event>,
    configuration: Configuration,
    window: Option<Window>,
    saved_state: Option<Vec<u8>>,
    is_state_awaited: bool,
    show_keyboard_frame: Option<ShowFrame>,
    let_go_of_window: Option<LetGo>,
}

pub(crate) struct Inbox {
    pub(crate) activity: Global<JObject<'static>>,
    pub(crate) delegate: Global<JObject<'static>>,
    pub(crate) bell: Arc<Bell>,
    number: i64,
    news: Mutex<News>,
    state_saved: Condvar,
}

static OPEN: Mutex<Vec<Arc<Inbox>>> = Mutex::new(Vec::new());

thread_local! {
    static OWN: RefCell<Option<Arc<Inbox>>> = const { RefCell::new(None) };
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Inbox {
    pub(crate) fn open(
        activity: Global<JObject<'static>>,
        delegate: Global<JObject<'static>>,
        saved_state: Option<Vec<u8>>,
    ) -> std::io::Result<i64> {
        static LAST: AtomicI64 = AtomicI64::new(0);
        let number = LAST.fetch_add(1, Ordering::Relaxed) + 1;
        let inbox = Self {
            activity,
            delegate,
            bell: Arc::new(Bell::new()?),
            number,
            news: Mutex::new(News {
                saved_state,
                ..News::default()
            }),
            state_saved: Condvar::new(),
        };
        lock(&OPEN).push(Arc::new(inbox));
        Ok(number)
    }

    pub(crate) fn numbered(number: i64) -> Option<Arc<Self>> {
        let open = lock(&OPEN);
        open.iter().find(|inbox| inbox.number == number).cloned()
    }

    pub(crate) fn of_this_thread() -> Option<Arc<Self>> {
        OWN.with_borrow(Clone::clone)
    }

    pub(crate) fn of_this_thread_or_in_front() -> Option<Arc<Self>> {
        Self::of_this_thread().or_else(|| lock(&OPEN).last().cloned())
    }

    pub(crate) fn run_app(self: &Arc<Self>, run: impl FnOnce()) {
        OWN.set(Some(Arc::clone(self)));
        run();
        OWN.take();
        self.forget_app();
    }

    // What the app gave may have the activity, and would keep it for good.
    fn forget_app(&self) {
        let mut news = lock(&self.news);
        (news.show_keyboard_frame, news.let_go_of_window) = (None, None);
    }

    pub(crate) fn come_to_front(&self) {
        let mut open = lock(&OPEN);
        if let Some(at) = open.iter().position(|inbox| inbox.number == self.number) {
            let inbox = open.remove(at);
            open.push(inbox);
        }
    }

    pub(crate) fn close(&self) {
        self.lose_window();
        lock(&OPEN).retain(|inbox| inbox.number != self.number);
        self.push(Event::Activity(ActivityEvent::Destroyed));
    }

    pub(crate) fn push(&self, event: Event) {
        {
            let events = &mut lock(&self.news).events;
            events.pop_if(|earlier| event.replaces(earlier));
            events.push(event);
        }
        self.bell.ring();
    }

    pub(crate) fn take_events(&self, events: &mut Vec<Event>) {
        std::mem::swap(&mut lock(&self.news).events, events);
    }

    pub(crate) fn configuration(&self) -> Configuration {
        lock(&self.news).configuration
    }

    pub(crate) fn configure(&self, now: Configuration) {
        let before = std::mem::replace(&mut lock(&self.news).configuration, now);
        if before != now {
            self.push(Event::ConfigurationChanged);
        }
    }

    pub(crate) fn saved_state(&self) -> Option<Vec<u8>> {
        lock(&self.news).saved_state.clone()
    }

    pub(crate) fn save_state(&self, state: Vec<u8>) {
        let mut news = lock(&self.news);
        news.saved_state = Some(state);
        news.is_state_awaited = false;
        self.state_saved.notify_all();
    }

    // The system waits for it on the main thread, so an app that takes long gets no more of it.
    pub(crate) fn ask_for_state(&self) -> Option<Vec<u8>> {
        lock(&self.news).is_state_awaited = true;
        self.push(Event::Activity(ActivityEvent::StateNeeded));
        let is_awaited = |news: &mut News| news.is_state_awaited;
        let news = lock(&self.news);
        let waited = self
            .state_saved
            .wait_timeout_while(news, LONGEST_SAVE, is_awaited);
        let (news, _) = waited.unwrap_or_else(PoisonError::into_inner);
        news.saved_state.clone()
    }

    pub(crate) fn on_keyboard_frame(&self, show: ShowFrame) {
        lock(&self.news).show_keyboard_frame = Some(show);
    }

    pub(crate) fn show_keyboard_frame(&self, vsync: Option<Instant>) {
        let show = lock(&self.news).show_keyboard_frame.clone();
        if let Some(show) = show {
            show(vsync);
        }
    }

    pub(crate) fn on_window_lost(&self, let_go: LetGo) {
        lock(&self.news).let_go_of_window = Some(let_go);
    }

    pub(crate) fn set_window(&self, window: Window) {
        let is_same = lock(&self.news).window.as_ref() == Some(&window);
        if is_same {
            return self.push(Event::Window(WindowEvent::Resized));
        }
        self.lose_window();
        lock(&self.news).window = Some(window);
        self.push(Event::Window(WindowEvent::Came));
    }

    pub(crate) fn lose_window(&self) {
        let let_go = {
            let mut news = lock(&self.news);
            if news.window.take().is_none() {
                return;
            }
            news.let_go_of_window.clone()
        };
        if let Some(let_go) = let_go {
            let_go();
        }
        self.push(Event::Window(WindowEvent::Went));
    }

    pub(crate) fn with_window<T>(&self, f: impl FnOnce(&Window) -> T) -> Option<T> {
        lock(&self.news).window.as_ref().map(f)
    }
}
