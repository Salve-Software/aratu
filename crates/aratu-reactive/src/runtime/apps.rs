//! Several apps on one thread. Their signals are in one graph, so that what one writes another reads.
//! An effect of an app that is not the current one waits until it is.

use std::rc::Rc;

use super::nodes::NodeId;
use super::{Context, Runtime, Value, flush, with};

pub(crate) const NOBODY: u32 = 0;
// In place of an app, on a signal of which each app has its own value.
const EACH: u32 = u32::MAX;

type Wake = Rc<dyn Fn()>;
type MakeValue = Rc<dyn Fn() -> Value>;

struct OpenApp {
    id: u32,
    wake: Wake,
    waiting: Vec<NodeId>,
    values: Vec<Value>,
}

struct SignalOfEach {
    signal: u32,
    initial: MakeValue,
}

pub(super) struct Apps {
    pub(super) current: u32,
    last: u32,
    open: Vec<OpenApp>,
    signals_of_each: Vec<SignalOfEach>,
    to_wake: Vec<Wake>,
}

impl Apps {
    pub(super) const fn new() -> Self {
        Self {
            current: NOBODY,
            last: NOBODY,
            open: Vec::new(),
            signals_of_each: Vec::new(),
            to_wake: Vec::new(),
        }
    }

    fn app(&mut self, id: u32) -> Option<&mut OpenApp> {
        self.open.iter_mut().find(|app| app.id == id)
    }
}

impl Runtime {
    pub(super) fn waits_for_its_app(&mut self, effect: NodeId) -> bool {
        let app = self.node(effect).map_or(NOBODY, |node| node.app);
        if app == self.apps.current {
            return false;
        }
        let Some(app) = self.apps.app(app) else {
            return false;
        };
        app.waiting.push(effect);
        if app.waiting.len() == 1 {
            let wake = Rc::clone(&app.wake);
            self.apps.to_wake.push(wake);
        }
        true
    }

    pub(super) fn has_a_value_for_each_app(&self, signal: u32) -> bool {
        self.nodes[signal as usize].app == EACH
    }

    pub(super) fn is_of_another_app(&self, reader: u32) -> bool {
        let app = self.nodes[reader as usize].app;
        app != self.apps.current && self.apps.open.iter().any(|open| open.id == app)
    }

    fn switch(&mut self, to: u32, mut values: Vec<Value>) -> Vec<Value> {
        for (own, value) in self.apps.signals_of_each.iter().zip(&mut values) {
            if let Some(shown) = &mut self.nodes[own.signal as usize].value {
                std::mem::swap(shown, value);
            }
        }
        let from = std::mem::replace(&mut self.apps.current, to);
        match self.apps.app(from) {
            Some(leaving) => std::mem::replace(&mut leaving.values, values),
            None => values,
        }
    }
}

pub(crate) fn open(wake: impl Fn() + 'static) -> u32 {
    with(|runtime| {
        runtime.apps.last += 1;
        let id = runtime.apps.last;
        runtime.apps.open.push(OpenApp {
            id,
            wake: Rc::new(wake),
            waiting: Vec::new(),
            values: Vec::new(),
        });
        id
    })
}

pub(crate) fn switch_to(id: u32) {
    if with(|runtime| runtime.apps.current) == id {
        return;
    }
    let kept = with(|runtime| {
        runtime
            .apps
            .app(id)
            .map(|app| std::mem::take(&mut app.values))
    });
    let mut values = kept.unwrap_or_default();
    let missing = |at: usize| {
        with(|runtime| {
            let own = runtime.apps.signals_of_each.get(at)?;
            Some(Rc::clone(&own.initial))
        })
    };
    while let Some(initial) = missing(values.len()) {
        values.push(initial());
    }
    drop(with(|runtime| runtime.switch(id, values)));
}

pub(crate) fn run_waiting() {
    let around = with(|runtime| {
        let current = runtime.apps.current;
        let waiting = runtime.apps.app(current).map(|app| &mut app.waiting);
        let waiting = waiting.map(std::mem::take).unwrap_or_default();
        runtime.pending.extend(waiting);
        runtime.begin_flush()
    });
    if let Some(around) = around {
        flush(around);
    }
}

// What waited and is still there belongs to no screen, and runs from now on in a turn of any app.
pub(crate) fn close(id: u32) {
    if with(|runtime| runtime.apps.current) == id {
        switch_to(NOBODY);
    }
    let closed = with(|runtime| {
        let mut open = runtime.apps.open.iter();
        let at = open.position(|app| app.id == id)?;
        let closed = runtime.apps.open.remove(at);
        runtime.pending.extend_from_slice(&closed.waiting);
        Some(closed)
    });
    drop(closed);
    if let Some(around) = with(Runtime::begin_flush) {
        flush(around);
    }
}

pub(crate) fn is_at_work() -> bool {
    with(|runtime| {
        let Context { observer, owner } = runtime.context;
        let is_outside = observer == NodeId::NONE && owner == NodeId::NONE;
        runtime.flushing || runtime.batch_depth > 0 || !is_outside
    })
}

pub(crate) fn give_each_app_a_value(signal: NodeId, initial: impl Fn() -> Value + 'static) {
    with(|runtime| {
        runtime.nodes[signal.index as usize].app = EACH;
        runtime.apps.signals_of_each.push(SignalOfEach {
            signal: signal.index,
            initial: Rc::new(initial),
        });
    });
}

pub(super) struct WakeAfterFlush;

impl Drop for WakeAfterFlush {
    fn drop(&mut self) {
        for wake in with(|runtime| std::mem::take(&mut runtime.apps.to_wake)) {
            wake();
        }
    }
}
