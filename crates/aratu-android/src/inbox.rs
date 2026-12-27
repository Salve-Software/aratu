//! What an activity and its app share: the events that wait for the app, and the window.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicI64, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use jni::objects::JObject;
use jni::refs::Global;
use jni::{Env, jni_sig, jni_str};

use crate::events::{Event, WindowEvent};
use crate::turns;
use crate::wakes::Bell;
use crate::window::Window;

const LONGEST_SAVE: Duration = Duration::from_secs(1);

/// What the system tells of the display and of what the user likes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Configuration {
    pub display_scale: f32,
    pub is_dark: bool,
    pub font_scale: f32,
    pub added_weight: i16,
    pub removes_animations: bool,
    pub has_more_contrast: bool,
}

impl Default for Configuration {
    fn default() -> Self {
        Self {
            display_scale: 1.0,
            is_dark: false,
            font_scale: 1.0,
            added_weight: 0,
            removes_animations: false,
            has_more_contrast: false,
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
    has_app: bool,
    was_replaced: bool,
    show_keyboard_frame: Option<ShowFrame>,
    let_go_of_window: Option<LetGo>,
}

pub(crate) struct Inbox {
    pub(crate) activity: Global<JObject<'static>>,
    pub(crate) delegate: Global<JObject<'static>>,
    pub(crate) bell: Arc<Bell>,
    pub(crate) is_on_main_thread: bool,
    pub(crate) number: i64,
    is_in_sight: AtomicBool,
    news: Mutex<News>,
    state_saved: Condvar,
}

static OPEN: Mutex<Vec<Arc<Inbox>>> = Mutex::new(Vec::new());

thread_local! {
    static OWN: RefCell<Option<Arc<Inbox>>> = const { RefCell::new(None) };
    static ACTS_FOR: RefCell<Option<Arc<Inbox>>> = const { RefCell::new(None) };
}

pub(crate) fn acting_for<R>(app: Option<Arc<Inbox>>, act: impl FnOnce() -> R) -> R {
    let around = ACTS_FOR.replace(app);
    let done = act();
    ACTS_FOR.set(around);
    done
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Inbox {
    pub(crate) fn open(
        activity: Global<JObject<'static>>,
        delegate: Global<JObject<'static>>,
        saved_state: Option<Vec<u8>>,
        is_on_main_thread: bool,
    ) -> std::io::Result<i64> {
        static LAST: AtomicI64 = AtomicI64::new(0);
        let number = LAST.fetch_add(1, Ordering::Relaxed) + 1;
        let inbox = Self {
            activity,
            delegate,
            bell: Arc::new(Bell::new()?),
            is_on_main_thread,
            number,
            is_in_sight: AtomicBool::new(false),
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
        let own = ACTS_FOR.with_borrow(Clone::clone);
        own.or_else(Self::of_this_thread)
            .or_else(|| lock(&OPEN).last().cloned())
    }

    pub(crate) fn run_app(
        self: &Arc<Self>,
        env: &mut Env,
        run: impl FnOnce(),
    ) -> jni::errors::Result<()> {
        turns::seats::open_app(|| {
            self.expect_app();
            self.make_own();
            run();
        });
        if turns::is_of_this_thread(self) {
            Ok(())
        } else {
            self.app_ended(env)
        }
    }

    pub(crate) fn make_own(self: &Arc<Self>) {
        OWN.set(Some(Arc::clone(self)));
    }

    pub(crate) fn is_in_sight(&self) -> bool {
        self.is_in_sight.load(Ordering::Relaxed)
    }

    pub(crate) fn set_in_sight(&self, is_in_sight: bool) {
        self.is_in_sight.store(is_in_sight, Ordering::Relaxed);
    }

    fn expect_app(&self) {
        let mut news = lock(&self.news);
        (news.has_app, news.was_replaced) = (true, false);
        let has_window = news.window.is_some();
        drop(news);
        if has_window {
            self.push(Event::Window(WindowEvent::Came));
        }
    }

    // What the app gave may have the activity, and would keep it for good.
    fn forget_app(&self, was_replaced: bool) {
        OWN.take();
        let mut news = lock(&self.news);
        (news.has_app, news.was_replaced) = (false, was_replaced);
        (news.show_keyboard_frame, news.let_go_of_window) = (None, None);
    }

    pub(crate) fn app_ended(&self, env: &mut Env) -> jni::errors::Result<()> {
        self.forget_app(false);
        env.call_method(&self.delegate, jni_str!("appEnded"), jni_sig!("()V"), &[])?;
        Ok(())
    }

    #[cfg(not(feature = "hosted"))]
    pub(crate) fn app_was_replaced(&self) {
        self.forget_app(true);
    }

    pub(crate) fn was_replaced(&self) -> bool {
        lock(&self.news).was_replaced
    }

    pub(crate) fn come_to_front(&self) {
        let mut open = lock(&OPEN);
        if let Some(at) = open.iter().position(|inbox| inbox.number == self.number) {
            let inbox = open.remove(at);
            open.push(inbox);
        }
    }

    pub(crate) fn close(&self) {
        lock(&OPEN).retain(|inbox| inbox.number != self.number);
    }

    pub(crate) fn add(&self, event: Event) {
        let events = &mut lock(&self.news).events;
        events.pop_if(|earlier| event.replaces(earlier));
        events.push(event);
    }

    pub(crate) fn push(&self, event: Event) {
        self.add(event);
        self.bell.ring();
    }

    pub(crate) fn take_events(&self, events: &mut Vec<Event>) {
        std::mem::swap(&mut lock(&self.news).events, events);
    }

    pub(crate) fn configuration(&self) -> Configuration {
        lock(&self.news).configuration
    }

    pub(crate) fn configure(&self, change: impl FnOnce(Configuration) -> Configuration) {
        let is_other = {
            let configuration = &mut lock(&self.news).configuration;
            let before = *configuration;
            *configuration = change(before);
            *configuration != before
        };
        if is_other {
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

    pub(crate) fn await_state(&self) {
        let mut news = lock(&self.news);
        news.is_state_awaited = news.has_app;
    }

    // The system waits for it on the main thread, so an app that takes long gets no more of it.
    pub(crate) fn awaited_state(&self) -> Option<Vec<u8>> {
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

    pub(crate) fn has_window(&self, window: &Window) -> bool {
        lock(&self.news).window.as_ref() == Some(window)
    }

    pub(crate) fn set_window(&self, window: Window) {
        lock(&self.news).window = Some(window);
    }

    pub(crate) fn lose_window(&self) -> Option<Window> {
        let (lost, let_go) = {
            let mut news = lock(&self.news);
            (news.window.take()?, news.let_go_of_window.clone())
        };
        if let Some(let_go) = let_go {
            let_go();
        }
        Some(lost)
    }

    pub(crate) fn with_window<T>(&self, f: impl FnOnce(&Window) -> T) -> Option<T> {
        lock(&self.news).window.as_ref().map(f)
    }
}
