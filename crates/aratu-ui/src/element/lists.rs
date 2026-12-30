//! Scrolling elements, lists and conditional children.

use std::cell::{Cell, RefCell};
use std::hash::{BuildHasher, Hash};
use std::rc::Rc;

use aratu_layout::{Axis, Justify, Scrolls};
use aratu_reactive::{Mistake, Signal, effect, provide, signal};
use aratu_scene::Rgba;
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};

use super::edges::Edges;
use super::props::{IntoProp, IntoState, Prop, copied};
use super::{Element, flex};
use crate::back::WayBack;
use crate::element_ref::ElementRef;
use crate::headless::device::is_iphone;
use crate::heights::Heights;
use crate::heights::cells::Columns;
use crate::host::cells::Grid;
use crate::host::edge_watch::{Edge, EdgeWatch};
use crate::host::pinned::Sticky;
use crate::host::stops::Stops;
use crate::{Insets, IntoItems};

/// What dragging the content of a scroll element does to the soft keyboard.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum KeyboardDismiss {
    #[default]
    Never,
    /// It goes away as the content starts to move.
    OnDrag,
    /// It follows a finger that goes down into it, and leaves if it is let go on its way down.
    Interactive,
}

/// A row that a list keeps in place, and where in the view it is: at the start for 0, at the end for 1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Anchor {
    pub row: usize,
    pub at: f32,
}

pub(crate) struct ScrollSpec {
    pub(crate) axis: Axis,
    pub(crate) goes_both_ways: bool,
    pub(crate) only_clips: bool,
    pub(crate) elastic: bool,
    pub(crate) stops: Stops,
    pub(crate) locked: Prop<bool>,
    pub(crate) content_insets: Option<Prop<Insets>>,
    pub(crate) insets_within: Option<ReadInsets>,
    pub(crate) sticks_to_end: bool,
    pub(crate) keyboard_dismiss: KeyboardDismiss,
    pub(crate) indicator: Option<Rgba>,
    pub(crate) indicator_across: Option<Rgba>,
    pub(crate) position: Option<Signal<f64>>,
    pub(crate) position_across: Option<Signal<f64>>,
    pub(crate) watches: Vec<EdgeWatch>,
    pub(crate) pull: Option<Signal<f32>>,
    pub(crate) rows: Option<RowSpec>,
}

impl ScrollSpec {
    fn that_only_clips() -> Self {
        Self {
            only_clips: true,
            elastic: false,
            ..Self::new(Axis::Vertical)
        }
    }

    fn new(axis: Axis) -> Self {
        Self {
            axis,
            goes_both_ways: false,
            only_clips: false,
            elastic: is_iphone(),
            stops: Stops::Anywhere,
            locked: Prop::Fixed(false),
            content_insets: None,
            insets_within: None,
            sticks_to_end: false,
            keyboard_dismiss: KeyboardDismiss::Never,
            indicator: None,
            indicator_across: None,
            position: None,
            position_across: None,
            watches: Vec::new(),
            pull: None,
            rows: None,
        }
    }

    pub(crate) fn copied(&self) -> Result<Self, &'static str> {
        if self.rows.is_some() {
            return Err("a list");
        }
        let has_position = self.position.is_some() || self.position_across.is_some();
        let is_told = has_position || self.pull.is_some() || !self.watches.is_empty();
        if is_told {
            return Err("a scroll that signals follow");
        }
        Ok(Self {
            locked: self.locked.copied()?,
            content_insets: copied(self.content_insets.as_ref())?,
            insets_within: self.insets_within.clone(),
            stops: self.stops.clone(),
            watches: Vec::new(),
            rows: None,
            ..*self
        })
    }
}

pub(crate) type ReadInsets = Rc<dyn Fn() -> Insets>;

type BuildOnce = Box<dyn FnOnce() -> Element>;

pub(crate) type KeyedList = Vec<(u64, Option<BuildOnce>)>;

pub(crate) struct EachSpec {
    pub(crate) list: Box<dyn FnMut() -> KeyedList>,
}

pub(crate) struct ShowSpec {
    pub(crate) when: Box<dyn Fn() -> bool>,
    pub(crate) build: Rc<dyn Fn() -> Element>,
    pub(crate) is_hidden: bool,
}

pub(crate) type Keys = Rc<dyn Fn(usize) -> u64>;

pub(crate) struct RowSpec {
    pub(crate) heights: Prop<Heights>,
    pub(crate) keys: Option<Keys>,
    pub(crate) kinds: Option<Keys>,
    pub(crate) keep_items: bool,
    pub(crate) build: Rc<dyn Fn(Signal<usize>) -> Element>,
    pub(crate) grid: Option<&'static Grid>,
    pub(crate) sticky: Option<&'static Sticky>,
    pub(crate) anchor: Prop<Option<Anchor>>,
    pub(crate) reordered: Option<ElementRef>,
}

impl RowSpec {
    fn take_heights(&mut self) -> Prop<Heights> {
        std::mem::replace(&mut self.heights, Prop::Fixed(Heights::default()))
    }

    pub(crate) fn change_heights(&mut self, change: impl Fn(Heights) -> Heights + 'static) {
        self.heights = match self.take_heights() {
            Prop::Fixed(heights) => Prop::Fixed(change(heights)),
            Prop::Reactive(heights) => Prop::Reactive(Box::new(move || change(heights()))),
        };
    }
}

/// A column that scrolls vertically.
#[track_caller]
pub fn scroll() -> Element {
    let mut element = flex(Axis::Vertical);
    element.layout.scrolls = Scrolls::Vertically;
    element.scroll = Some(Box::new(ScrollSpec::new(Axis::Vertical)));
    element
}

/// A row that scrolls horizontally.
#[track_caller]
pub fn horizontal_scroll() -> Element {
    scroll().horizontal()
}

/// Mounts `child` while `when` is true.
#[track_caller]
pub fn show<Kind>(
    when: impl IntoProp<bool, Kind>,
    child: impl Fn() -> Element + 'static,
) -> Element {
    let mut element = flex(Axis::Vertical);
    element.edges = Edges::AS_CHILDREN;
    element.layout.hidden = true;
    element.show = Some(Box::new(ShowSpec {
        when: when.into_reader(),
        build: Rc::new(child),
        is_hidden: false,
    }));
    element
}

/// Shows what `child` makes of a state, such as one of loading, failed and there, and makes it anew
/// once that is another one. What it shows is as large as the element.
#[track_caller]
pub fn one_of<T: Clone + PartialEq + 'static, Kind>(
    state: impl IntoState<T, Kind>,
    child: impl Fn(T) -> Element + 'static,
) -> Element {
    let state = state.into_state();
    let last: RefCell<Option<(usize, T)>> = RefCell::new(None);
    let numbered = move || {
        let state = state();
        let number = match &*last.borrow() {
            Some((number, before)) if *before == state => *number,
            Some((number, _)) => number + 1,
            None => 0,
        };
        last.replace(Some((number, state.clone())));
        vec![(number, state)]
    };
    let child = move |(_, state)| child(state).filling_rest();
    flex(Axis::Vertical).each_once(numbered, |(number, _)| *number, child)
}

/// Mounts `child` over the whole app while `when` is true, for sheets, dialogs and menus. The last
/// one to open is on top. It can be anywhere in the tree, where it takes no space.
#[track_caller]
pub fn overlay<Kind>(
    when: impl IntoProp<bool, Kind>,
    child: impl Fn() -> Element + 'static,
) -> Element {
    let child = move || {
        provide(WayBack(Box::new(|| false)));
        child()
    };
    let mut element = show(when, child).absolute().inset(0.0);
    element.is_over_app = true;
    element
}

/// A list of `count` rows of the same height. Only the rows near the visible area are mounted.
#[track_caller]
pub fn list<Kind>(
    count: impl IntoProp<usize, Kind>,
    row_height: f32,
    row: impl Fn(Signal<usize>) -> Element + 'static,
) -> Element {
    let uniform = move |count| Heights::uniform(count, row_height);
    virtualized(count.into_prop().0, uniform, row)
}

/// A list with a height for each row. Every height must be positive and finite.
#[track_caller]
pub fn variable_list<Kind>(
    heights: impl IntoProp<Vec<f32>, Kind>,
    row: impl Fn(Signal<usize>) -> Element + 'static,
) -> Element {
    virtualized(heights.into_prop().0, Heights::variable, row)
}

/// A list whose rows are measured when they are mounted; until then their height is estimated.
#[track_caller]
pub fn measured_list<Kind>(
    count: impl IntoProp<usize, Kind>,
    estimated_height: f32,
    row: impl Fn(Signal<usize>) -> Element + 'static,
) -> Element {
    assert!(
        estimated_height.is_finite() && estimated_height >= 1.0,
        "estimated row height must be finite and at least one point"
    );
    virtualized(
        count.into_prop().0,
        move |count| Heights::measured(count, estimated_height),
        row,
    )
}

#[track_caller]
pub(crate) fn virtualized<T: 'static>(
    sizes: Prop<T>,
    convert: impl Fn(T) -> Heights + 'static,
    row: impl Fn(Signal<usize>) -> Element + 'static,
) -> Element {
    let heights = match sizes {
        Prop::Fixed(value) => Prop::Fixed(convert(value)),
        Prop::Reactive(read) => Prop::Reactive(Box::new(move || convert(read()))),
    };
    let mut element = scroll();
    if let Some(scroll) = &mut element.scroll {
        scroll.rows = Some(RowSpec {
            heights,
            keys: None,
            kinds: None,
            keep_items: false,
            build: Rc::new(row),
            grid: None,
            sticky: None,
            anchor: Prop::Fixed(None),
            reordered: None,
        });
    }
    element
}

impl Element {
    /// Lays the content of a scroll element out from left to right, and scrolls it that way. The heights
    /// of a list are widths then, and its rows are as tall as the list.
    pub fn horizontal(mut self) -> Self {
        let mut scrolls = Scrolls::Horizontally;
        self = self.with_scroll("horizontal", |scroll| {
            scroll.axis = Axis::Horizontal;
            if scroll.goes_both_ways {
                scrolls = Scrolls::BothWays;
            }
        });
        self.layout.direction = Axis::Horizontal;
        self.layout.scrolls = scrolls;
        self
    }

    /// Scrolls the other way too, as a table or a map does. All in it is as wide as the widest, or as tall
    /// as the tallest if it is `horizontal`.
    pub fn both_ways(mut self) -> Self {
        self = self.with_scroll("both_ways", |scroll| scroll.goes_both_ways = true);
        self.layout.scrolls = Scrolls::BothWays;
        self
    }

    /// Tells which rows are headers, for `sticky_headers`. Each takes a whole line of a list that has
    /// `columns`. All rows are asked for whenever the list changes.
    pub fn headers(self, is_header: impl Fn(usize) -> bool + 'static) -> Self {
        self.with_rows("headers", |rows| {
            let is_header = Rc::new(is_header);
            let (of_kind, heights) = (Rc::clone(&is_header), rows.take_heights().reader());
            let kinds = Rc::new(move |index| u64::from(of_kind(index)));
            rows.kinds.get_or_insert(kinds);
            rows.heights = Prop::Reactive(Box::new(move || {
                let heights = heights();
                let headers = (0..heights.count()).filter(|index| is_header(*index));
                let headers = headers.collect();
                heights.with_headers(headers)
            }));
        })
    }

    /// Keeps the last of the `headers` that went by at the top of the list, until the next one comes.
    pub fn sticky_headers(self) -> Self {
        self.with_rows("sticky_headers", |rows| {
            rows.sticky = Some(&Sticky::OF_HEADERS);
        })
    }

    /// Shows a row of the list wherever it is, and keeps it in place while rows are measured, come and
    /// go and the view changes size, until the content is scrolled. Another anchor takes the list to it.
    pub fn anchored<Kind>(self, anchor: impl IntoProp<Option<Anchor>, Kind>) -> Self {
        self.with_rows("anchored", |rows| rows.anchor = anchor.into_prop().0)
    }

    /// Identifies the rows by key, so that each one follows its item when the list changes. The row of
    /// an item that went reads nothing more, so that `items[index.get()]` needs no check.
    pub fn keys<K: Hash>(self, key: impl Fn(usize) -> K + 'static) -> Self {
        self.with_rows("keys", |rows| {
            rows.keys = Some(Rc::new(move |index| FxBuildHasher.hash_one(key(index))));
        })
    }

    /// Tells the kind of each row, such as a header or a message. A row that scrolls out of sight is
    /// used again for others of its kind only, so that what is in it does not have to be built again.
    pub fn kinds<K: Hash>(self, kind: impl Fn(usize) -> K + 'static) -> Self {
        self.with_rows("kinds", |rows| {
            rows.kinds = Some(Rc::new(move |index| FxBuildHasher.hash_one(kind(index))));
        })
    }

    /// Shows a scroll indicator while the content scrolls.
    pub fn scroll_indicator(self, color: Rgba) -> Self {
        self.with_scroll("scroll_indicator", |scroll| scroll.indicator = Some(color))
    }

    /// Shows one for the other way of a `both_ways`, while its content goes that way.
    pub fn scroll_indicator_across(self, color: Rgba) -> Self {
        self.with_scroll("scroll_indicator_across", |scroll| {
            scroll.indicator_across = Some(color);
        })
    }

    /// Shows the rows of a list side by side, this many in a line, as the cells of a grid. A `gap` is on
    /// all sides of them, and a line is as tall as the tallest cell in it.
    pub fn columns<Kind>(self, columns: impl IntoProp<usize, Kind>) -> Self {
        let columns = columns.into_prop().0;
        self.in_lines(
            "columns",
            match columns {
                Prop::Fixed(columns) => Prop::Fixed(Columns::Number(columns)),
                Prop::Reactive(read) => Prop::Reactive(Box::new(move || Columns::Number(read()))),
            },
        )
    }

    /// Like `columns`, with as many as fit if each has at least this width, in points: more on a tablet
    /// and on a phone that is turned.
    pub fn columns_at_least(self, points: f32) -> Self {
        assert!(points > 0.0, "a column is wider than nothing");
        self.in_lines("columns_at_least", Prop::Fixed(Columns::AtLeast(points)))
    }

    fn in_lines(self, method: &str, columns: Prop<Columns>) -> Self {
        self.with_rows(method, |rows| {
            rows.grid = Some(&Grid::OF_COLUMNS);
            match columns {
                Prop::Fixed(columns) => {
                    rows.change_heights(move |heights| heights.in_columns(columns));
                }
                Prop::Reactive(columns) => {
                    let heights = rows.take_heights().reader();
                    let heights = move || heights().in_columns(columns());
                    rows.heights = Prop::Reactive(Box::new(heights));
                }
            }
        })
    }

    /// Enables the elastic effect at the ends of the content. It is on by default on iOS.
    pub fn overscroll(self, enabled: bool) -> Self {
        self.with_scroll("overscroll", |scroll| scroll.elastic = enabled)
    }

    /// Makes the scroll stop at multiples of the size of the element.
    pub fn paged(self) -> Self {
        self.with_scroll("paged", |scroll| scroll.stops = Stops::AtPages)
    }

    /// Makes the scroll stop at multiples of `step`, for a shelf of cards that are narrower than it: the width
    /// of a card and the gap after it. A fast finger goes past more than one.
    pub fn snap_every<Kind>(self, step: impl IntoProp<f32, Kind>) -> Self {
        let told = Rc::new(Cell::new(0.0));
        let stops = Stops::Every(Rc::clone(&told));
        match step.into_prop().0 {
            Prop::Fixed(step) => told.set(step),
            Prop::Reactive(step) => {
                effect(move || told.set(step()));
            }
        }
        self.with_scroll("snap_every", |scroll| scroll.stops = stops)
    }

    /// Keeps fingers and wheels from scrolling the element while `when` is true. Their drags go to
    /// what is around it, and the app can still scroll it.
    pub fn scroll_locked<Kind>(self, when: impl IntoProp<bool, Kind>) -> Self {
        self.with_scroll("scroll_locked", |scroll| scroll.locked = when.into_prop().0)
    }

    /// Has the content rest this far inside of the edges that it scrolls to, and go on under what
    /// covers them, as a header or a tab bar. At its start the position is under zero by the first.
    pub fn content_insets<Kind>(self, insets: impl IntoProp<Insets, Kind>) -> Self {
        self.with_scroll("content_insets", |scroll| {
            scroll.content_insets = Some(insets.into_prop().0);
        })
    }

    /// Gives `content_insets` to what scrolls down in the element, however deep, if it has none of its
    /// own, as to a list that is there only at times. The element clips what is in it.
    pub fn content_insets_within<Kind>(self, insets: impl IntoProp<Insets, Kind>) -> Self {
        let mut element = self.clip();
        if let Some(scroll) = &mut element.scroll {
            scroll.insets_within = Some(insets.into_reader().into());
        }
        element
    }

    /// Shows the end of the content first, and follows it as the content grows, until it is scrolled
    /// away. What is at the end of the view stays there when the view changes size.
    pub fn stick_to_end(mut self) -> Self {
        self = self.with_scroll("stick_to_end", |scroll| scroll.sticks_to_end = true);
        self.layout.justify = Justify::SafeEnd;
        self
    }

    /// Sets how dragging the content puts the soft keyboard away. By default it stays.
    pub fn keyboard_dismiss(self, dismiss: KeyboardDismiss) -> Self {
        self.with_scroll("keyboard_dismiss", |scroll| {
            scroll.keyboard_dismiss = dismiss;
        })
    }

    /// Binds the scroll offset, in points, to a signal, both ways. An offset past the end is the end.
    pub fn position(self, position: Signal<f64>) -> Self {
        self.with_scroll("position", |scroll| scroll.position = Some(position))
    }

    /// Binds how far the content of a `both_ways` is the other way: sideways, or down if it is
    /// `horizontal`.
    pub fn position_across(self, position: Signal<f64>) -> Self {
        self.with_scroll("position_across", |scroll| {
            scroll.position_across = Some(position);
        })
    }

    /// Tells a signal whether the start of the content is in sight, or no farther than `within`
    /// points.
    pub fn near_start(self, within: f32, is_near: Signal<bool>) -> Self {
        self.watch("near_start", Edge::Start, within, is_near)
    }

    /// Tells a signal whether the end of the content is in sight, or no farther than `within`
    /// points.
    pub fn near_end(self, within: f32, is_near: Signal<bool>) -> Self {
        self.watch("near_end", Edge::End, within, is_near)
    }

    /// Tells a signal how far a finger holds the content past its start, in points: less and less for
    /// each one that the finger goes, and 0 once it lets go.
    pub fn pull(self, distance: Signal<f32>) -> Self {
        self.with_scroll("pull", |scroll| scroll.pull = Some(distance))
    }

    fn watch(self, name: &str, edge: Edge, within: f32, is_near: Signal<bool>) -> Self {
        self.with_scroll(name, |scroll| {
            scroll.watches.push(EdgeWatch {
                edge,
                within: f64::from(within),
                is_near,
            });
        })
    }

    /// Hides what the children have outside of the box of the element, also from touches: past its
    /// border and the corners that it rounds. Elements that scroll always do it.
    pub fn clip(mut self) -> Self {
        let spec = || Box::new(ScrollSpec::that_only_clips());
        self.scroll.get_or_insert_with(spec);
        self
    }

    /// Adds one child for each item, in their order. The key is what an item has for itself, such as
    /// its `id`. The child gets a signal of its item, and stays as long as the key does.
    pub fn each<T: PartialEq + 'static, K: Hash, Kind>(
        mut self,
        items: impl IntoItems<T, Kind>,
        key: impl Fn(&T) -> K + 'static,
        child: impl Fn(Signal<T>) -> Element + 'static,
    ) -> Self {
        let child = Rc::new(self.fitting(child));
        let items = items.into_item_reader();
        let shown: Rc<RefCell<ShownItems<T>>> = Rc::default();
        let last = Rc::clone(&shown);
        let items = move || {
            last.borrow_mut().waiting.clear();
            items()
        };
        self.keyed(items, key, move |key, item, is_new| {
            let held = shown.borrow().signal(key).filter(|_| !is_new);
            if let Some(held) = held {
                held.set(item);
                return None;
            }
            shown.borrow_mut().waiting.insert(key, item);
            let (child, shown) = (Rc::clone(&child), Rc::clone(&shown));
            is_new.then(|| Box::new(move || child(ShownItems::show(&shown, key))) as BuildOnce)
        })
    }

    /// Adds one child for each value, in their order. A value is its own key, as a name or an `id`
    /// is: another value is another child.
    pub fn each_value<T: Hash + 'static>(
        self,
        values: impl Fn() -> Vec<T> + 'static,
        child: impl Fn(T) -> Element + 'static,
    ) -> Self {
        self.each_once(values, |value| FxBuildHasher.hash_one(value), child)
    }

    pub(crate) fn each_once<T: 'static, K: Hash>(
        mut self,
        items: impl Fn() -> Vec<T> + 'static,
        key: impl Fn(&T) -> K + 'static,
        child: impl Fn(T) -> Element + 'static,
    ) -> Self {
        let child = Rc::new(self.fitting(child));
        self.keyed(items, key, move |_, item, is_new| {
            let child = Rc::clone(&child);
            is_new.then(|| Box::new(move || child(item)) as BuildOnce)
        })
    }

    fn keyed<T: 'static, K: Hash>(
        mut self,
        items: impl Fn() -> Vec<T> + 'static,
        key: impl Fn(&T) -> K + 'static,
        mut build: impl FnMut(u64, T, bool) -> Option<BuildOnce> + 'static,
    ) -> Self {
        let source = self.source;
        let mut known: FxHashSet<u64> = FxHashSet::default();
        let list = move || {
            let items = items();
            let mut seen = FxHashSet::with_capacity_and_hasher(items.len(), FxBuildHasher);
            let mut list: KeyedList = Vec::with_capacity(items.len());
            for item in items {
                let key = FxBuildHasher.hash_one(key(&item));
                if seen.insert(key) {
                    list.push((key, build(key, item, !known.contains(&key))));
                } else {
                    source.tell(Mistake::SameKey);
                }
            }
            known = seen;
            list
        };
        self.each = Some(EachSpec {
            list: Box::new(list),
        });
        self
    }
}

// What the children of an `each` show, by their keys. An item waits until its child is built.
struct ShownItems<T> {
    waiting: FxHashMap<u64, T>,
    signals: FxHashMap<u64, Signal<T>>,
}

impl<T> Default for ShownItems<T> {
    fn default() -> Self {
        Self {
            waiting: FxHashMap::default(),
            signals: FxHashMap::default(),
        }
    }
}

impl<T: 'static> ShownItems<T> {
    fn signal(&self, key: u64) -> Option<Signal<T>> {
        let signal = self.signals.get(&key).copied();
        signal.filter(|signal| signal.is_alive())
    }

    fn show(shown: &RefCell<Self>, key: u64) -> Signal<T> {
        let mut shown = shown.borrow_mut();
        let item = shown.waiting.remove(&key).expect("an item with its child");
        let item = signal(item);
        if shown.signals.len() == shown.signals.capacity() {
            shown.signals.retain(|_, signal| signal.is_alive());
        }
        shown.signals.insert(key, item);
        item
    }
}
