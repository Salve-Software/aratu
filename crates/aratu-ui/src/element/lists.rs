//! Scrolling elements, lists and conditional children.

use std::hash::{BuildHasher, Hash};
use std::rc::Rc;

use aratu_layout::{Axis, Justify, Scrolls};
use aratu_reactive::Signal;
use aratu_scene::Rgba;
use rustc_hash::{FxBuildHasher, FxHashSet};

use super::props::{IntoProp, Prop};
use super::{Element, flex};
use crate::Insets;
use crate::element_ref::ElementRef;
use crate::heights::Heights;
use crate::host::edge_watch::{Edge, EdgeWatch};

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
    pub(crate) paged: bool,
    pub(crate) locked: Prop<bool>,
    pub(crate) content_insets: Prop<Insets>,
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
            elastic: cfg!(target_os = "ios"),
            paged: false,
            locked: Prop::Fixed(false),
            content_insets: Prop::Fixed(Insets::default()),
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
            content_insets: self.content_insets.copied()?,
            watches: Vec::new(),
            rows: None,
            ..*self
        })
    }
}

type BuildOnce = Box<dyn FnOnce() -> Element>;

pub(crate) type KeyedList = Vec<(u64, Option<BuildOnce>)>;

pub(crate) struct EachSpec {
    pub(crate) list: Box<dyn FnMut() -> KeyedList>,
}

pub(crate) struct ShowSpec {
    pub(crate) when: Box<dyn Fn() -> bool>,
    pub(crate) build: Rc<dyn Fn() -> Element>,
}

pub(crate) type Keys = Rc<dyn Fn(usize) -> u64>;

pub(crate) struct RowSpec {
    pub(crate) heights: Prop<Heights>,
    pub(crate) keys: Option<Keys>,
    pub(crate) kinds: Option<Keys>,
    pub(crate) build: Rc<dyn Fn(Signal<usize>) -> Element>,
    pub(crate) headers: Option<Rc<[usize]>>,
    pub(crate) sticky: bool,
    pub(crate) anchor: Prop<Option<Anchor>>,
    pub(crate) reordered: Option<ElementRef>,
}

/// A column that scrolls vertically.
#[track_caller]
pub fn scroll() -> Element {
    let mut element = flex(Axis::Vertical);
    (element.layout.scrolls, element.layout.shrink) = (Scrolls::Vertically, 1.0);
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
    element.layout.hidden = true;
    element.show = Some(Box::new(ShowSpec {
        when: when.into_reader(),
        build: Rc::new(child),
    }));
    element
}

/// Mounts `child` over the whole app while `when` is true, for sheets, dialogs and menus. The last
/// one to open is on top. It can be anywhere in the tree, where it takes no space.
#[track_caller]
pub fn overlay<Kind>(
    when: impl IntoProp<bool, Kind>,
    child: impl Fn() -> Element + 'static,
) -> Element {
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
    let uniform = move |count| Heights::Uniform {
        count,
        height: row_height,
    };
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
        move |count| {
            Heights::Measured(crate::heights::measured::MeasuredHeights::new(
                count,
                estimated_height,
            ))
        },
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
            build: Rc::new(row),
            headers: None,
            sticky: false,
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
        let scroll = self.scroll.as_mut().filter(|scroll| !scroll.only_clips);
        if let Some(scroll) = scroll {
            scroll.axis = Axis::Horizontal;
            scroll.goes_both_ways &= scroll.rows.is_none();
            let scrolls = if scroll.goes_both_ways {
                Scrolls::BothWays
            } else {
                Scrolls::Horizontally
            };
            self.layout.direction = Axis::Horizontal;
            self.layout.scrolls = scrolls;
        }
        self
    }

    /// Scrolls the other way too, as a table or a map does. All in it is as wide as the widest, or as tall
    /// as the tallest if it is `horizontal`. It does nothing on a horizontal list.
    pub fn both_ways(mut self) -> Self {
        let scroll = self.scroll.as_mut().filter(|scroll| !scroll.only_clips);
        let may = |scroll: &ScrollSpec| scroll.axis == Axis::Vertical || scroll.rows.is_none();
        if let Some(scroll) = scroll.filter(|scroll| may(scroll)) {
            scroll.goes_both_ways = true;
            self.layout.scrolls = Scrolls::BothWays;
        }
        self
    }

    /// Keeps the header of the current section at the top of a `section_list`.
    pub fn sticky_headers(mut self) -> Self {
        if let Some(rows) = self.scroll.as_mut().and_then(|scroll| scroll.rows.as_mut()) {
            rows.sticky = true;
        }
        self
    }

    /// Shows a row of the list wherever it is, and keeps it in place while rows are measured, come and
    /// go and the view changes size, until the content is scrolled. Another anchor takes the list to it.
    pub fn anchored<Kind>(mut self, anchor: impl IntoProp<Option<Anchor>, Kind>) -> Self {
        if let Some(rows) = self.scroll.as_mut().and_then(|scroll| scroll.rows.as_mut()) {
            rows.anchor = anchor.into_prop().0;
        }
        self
    }

    /// Identifies the rows by key, so that each one follows its item when the list changes.
    pub fn keys<K: Hash>(mut self, key: impl Fn(usize) -> K + 'static) -> Self {
        let rows = self.scroll.as_mut().and_then(|scroll| scroll.rows.as_mut());
        if let Some(rows) = rows {
            rows.keys = Some(Rc::new(move |index| FxBuildHasher.hash_one(key(index))));
        }
        self
    }

    /// Tells the kind of each row, such as a header or a message. A row that scrolls out of sight is
    /// used again for others of its kind only, so that what is in it does not have to be built again.
    pub fn kinds<K: Hash>(mut self, kind: impl Fn(usize) -> K + 'static) -> Self {
        let rows = self.scroll.as_mut().and_then(|scroll| scroll.rows.as_mut());
        if let Some(rows) = rows {
            rows.kinds = Some(Rc::new(move |index| FxBuildHasher.hash_one(kind(index))));
        }
        self
    }

    /// Shows a scroll indicator while the content scrolls.
    pub fn scroll_indicator(mut self, color: Rgba) -> Self {
        if let Some(scroll) = &mut self.scroll {
            scroll.indicator = Some(color);
        }
        self
    }

    /// Shows one for the other way of a `both_ways`, while its content goes that way.
    pub fn scroll_indicator_across(mut self, color: Rgba) -> Self {
        if let Some(scroll) = &mut self.scroll {
            scroll.indicator_across = Some(color);
        }
        self
    }

    /// Enables the elastic effect at the ends of the content. It is on by default on iOS.
    pub fn overscroll(mut self, enabled: bool) -> Self {
        if let Some(scroll) = &mut self.scroll {
            scroll.elastic = enabled;
        }
        self
    }

    /// Makes the scroll stop at multiples of the size of the element.
    pub fn paged(mut self) -> Self {
        if let Some(scroll) = &mut self.scroll {
            scroll.paged = true;
        }
        self
    }

    /// Keeps fingers and wheels from scrolling the element while `when` is true. Their drags go to
    /// what is around it, and the app can still scroll it.
    pub fn scroll_locked<Kind>(mut self, when: impl IntoProp<bool, Kind>) -> Self {
        if let Some(scroll) = &mut self.scroll {
            scroll.locked = when.into_prop().0;
        }
        self
    }

    /// Has the content rest this far inside of the edges that it scrolls to, and go on under what
    /// covers them, as a header or a tab bar. At its start the position is under zero by the first.
    pub fn content_insets<Kind>(mut self, insets: impl IntoProp<Insets, Kind>) -> Self {
        if let Some(scroll) = &mut self.scroll {
            scroll.content_insets = insets.into_prop().0;
        }
        self
    }

    /// Shows the end of the content first, and follows it as the content grows, until it is scrolled
    /// away. What is at the end of the view stays there when the view changes size.
    pub fn stick_to_end(mut self) -> Self {
        if let Some(scroll) = &mut self.scroll {
            scroll.sticks_to_end = true;
            self.layout.justify = Justify::SafeEnd;
        }
        self
    }

    /// Sets how dragging the content puts the soft keyboard away. By default it stays.
    pub fn keyboard_dismiss(mut self, dismiss: KeyboardDismiss) -> Self {
        if let Some(scroll) = &mut self.scroll {
            scroll.keyboard_dismiss = dismiss;
        }
        self
    }

    /// Binds the scroll offset, in points, to a signal, both ways. An offset past the end is the end.
    pub fn position(mut self, position: Signal<f64>) -> Self {
        if let Some(scroll) = &mut self.scroll {
            scroll.position = Some(position);
        }
        self
    }

    /// Binds how far the content of a `both_ways` is the other way: sideways, or down if it is
    /// `horizontal`.
    pub fn position_across(mut self, position: Signal<f64>) -> Self {
        if let Some(scroll) = &mut self.scroll {
            scroll.position_across = Some(position);
        }
        self
    }

    /// Tells a signal whether the start of the content is in sight, or no farther than `within`
    /// points.
    pub fn near_start(self, within: f32, is_near: Signal<bool>) -> Self {
        self.watch(Edge::Start, within, is_near)
    }

    /// Tells a signal whether the end of the content is in sight, or no farther than `within`
    /// points.
    pub fn near_end(self, within: f32, is_near: Signal<bool>) -> Self {
        self.watch(Edge::End, within, is_near)
    }

    /// Tells a signal how far a finger holds the content past its start, in points: less and less for
    /// each one that the finger goes, and 0 once it lets go.
    pub fn pull(mut self, distance: Signal<f32>) -> Self {
        if let Some(scroll) = &mut self.scroll {
            scroll.pull = Some(distance);
        }
        self
    }

    fn watch(mut self, edge: Edge, within: f32, is_near: Signal<bool>) -> Self {
        if let Some(scroll) = &mut self.scroll {
            scroll.watches.push(EdgeWatch {
                edge,
                within: f64::from(within),
                is_near,
            });
        }
        self
    }

    /// Hides what the children have outside of the box of the element, also from touches: past its
    /// border and the corners that it rounds. Elements that scroll always do it.
    pub fn clip(mut self) -> Self {
        let spec = || Box::new(ScrollSpec::that_only_clips());
        self.scroll.get_or_insert_with(spec);
        self
    }

    /// Adds one child per item, identified by key and kept in the order of the items.
    pub fn each<T: 'static, K: Hash>(
        mut self,
        items: impl Fn() -> Vec<T> + 'static,
        key: impl Fn(&T) -> K + 'static,
        child: impl Fn(T) -> Element + 'static,
    ) -> Self {
        let child = Rc::new(child);
        let mut known: FxHashSet<u64> = FxHashSet::default();
        let list = move || {
            let items = items();
            let mut seen = FxHashSet::with_capacity_and_hasher(items.len(), FxBuildHasher);
            let mut list: KeyedList = Vec::with_capacity(items.len());
            for item in items {
                let id = FxBuildHasher.hash_one(key(&item));
                if !seen.insert(id) {
                    continue;
                }
                let is_new = !known.contains(&id);
                let build = is_new.then(|| {
                    let child = Rc::clone(&child);
                    Box::new(move || child(item)) as BuildOnce
                });
                list.push((id, build));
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
