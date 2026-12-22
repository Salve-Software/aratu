//! Elements that scroll, and the ones that build what is in them as it is needed.

use std::hash::{BuildHasher, Hash};
use std::rc::Rc;

use aratu_layout::Axis;
use aratu_reactive::Signal;
use aratu_scene::Rgba;
use rustc_hash::{FxBuildHasher, FxHashMap};

use super::props::{IntoProp, Prop};
use super::{Element, flex};
use crate::heights::Heights;

/// How a scroll element goes, and the rows it builds when it is a list.
pub(crate) struct ScrollSpec {
    pub(crate) axis: Axis,
    pub(crate) elastic: bool,
    pub(crate) paged: bool,
    pub(crate) indicator: Option<Rgba>,
    pub(crate) position: Option<Signal<f64>>,
    pub(crate) rows: Option<RowSpec>,
}

impl ScrollSpec {
    fn new(axis: Axis) -> Option<Box<Self>> {
        Some(Box::new(Self {
            axis,
            elastic: cfg!(target_os = "ios"),
            paged: false,
            indicator: None,
            position: None,
            rows: None,
        }))
    }
}

/// A keyed list as it should be now: each child's id, and how to build the ones that are new.
pub(crate) type KeyedList = Vec<(u32, Option<Box<dyn FnOnce() -> Element>>)>;

/// The children an `each` keeps in step with a list.
pub(crate) struct KeyedSpec {
    pub(crate) list: Box<dyn FnMut() -> KeyedList>,
}

/// What a `show` mounts, and the condition it mounts it on.
pub(crate) struct RegionSpec {
    pub(crate) when: Box<dyn Fn() -> bool>,
    pub(crate) build: Rc<dyn Fn() -> Element>,
}

/// What tells the rows of a list from one another: a number for what each index shows.
pub(crate) type Keys = Rc<dyn Fn(usize) -> u64>;

/// The rows of a `list`: how many, how tall, and how to build the one that shows an index.
pub(crate) struct RowSpec {
    pub(crate) heights: Prop<Heights>,
    pub(crate) keys: Option<Keys>,
    pub(crate) build: Rc<dyn Fn(Signal<usize>) -> Element>,
    pub(crate) heads: Option<Rc<[usize]>>,
    pub(crate) sticky: bool,
}

/// A column that scrolls: its children keep their height and show only inside its box.
pub fn scroll() -> Element {
    let mut element = flex(Axis::Vertical);
    (element.layout.scrolls, element.layout.shrink) = (Some(Axis::Vertical), 1.0);
    element.scroll = ScrollSpec::new(Axis::Vertical);
    element
}

/// A row that scrolls horizontally while its children keep their widths.
pub fn horizontal_scroll() -> Element {
    let mut element = flex(Axis::Horizontal);
    (element.layout.scrolls, element.layout.shrink) = (Some(Axis::Horizontal), 1.0);
    element.scroll = ScrollSpec::new(Axis::Horizontal);
    element
}

/// Mounts what `child` builds while `when` is true, and disposes of all of it when it is not.
pub fn show(when: impl Fn() -> bool + 'static, child: impl Fn() -> Element + 'static) -> Element {
    let mut element = flex(Axis::Vertical);
    element.layout.hidden = true;
    element.region = Some(Box::new(RegionSpec {
        when: Box::new(when),
        build: Rc::new(child),
    }));
    element
}

/// A scroll element over `count` rows of one height, which builds only the ones near its box.
pub fn list<Kind>(
    count: impl IntoProp<usize, Kind>,
    row_height: f32,
    row: impl Fn(Signal<usize>) -> Element + 'static,
) -> Element {
    let uniform = move |count| Heights::Uniform {
        count,
        height: row_height,
    };
    rows(count.into_prop().0, uniform, row)
}

/// A virtualized list with one positive finite height per index, supplied directly or by a signal read.
pub fn variable_list<Kind>(
    heights: impl IntoProp<Vec<f32>, Kind>,
    row: impl Fn(Signal<usize>) -> Element + 'static,
) -> Element {
    rows(heights.into_prop().0, Heights::variable, row)
}

/// A virtualized list that measures rows as they mount and uses an estimate for unseen rows.
pub fn measured_list<Kind>(
    count: impl IntoProp<usize, Kind>,
    estimated_height: f32,
    row: impl Fn(Signal<usize>) -> Element + 'static,
) -> Element {
    assert!(
        estimated_height.is_finite() && estimated_height >= 1.0,
        "estimated row height must be finite and at least one point"
    );
    rows(
        count.into_prop().0,
        move |count| Heights::Measured(crate::heights::Measured::new(count, estimated_height)),
        row,
    )
}

pub(crate) fn rows<T: 'static>(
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
            build: Rc::new(row),
            heads: None,
            sticky: false,
        });
    }
    element
}

impl Element {
    /// Keeps the header of the section at the top of a `section_list` there, until the next pushes it.
    pub fn sticky_headers(mut self) -> Self {
        if let Some(rows) = self.scroll.as_mut().and_then(|scroll| scroll.rows.as_mut()) {
            rows.sticky = true;
        }
        self
    }

    /// Tells the rows of a list from one another by what `key` gives for each index, for each row to
    /// go with what it shows when the list changes. A row with `animate_layout` springs to its
    /// place, and one with `transition` comes and leaves; what is in sight stays where it is when
    /// rows come or go above it.
    pub fn keys<K: Hash>(mut self, key: impl Fn(usize) -> K + 'static) -> Self {
        let rows = self.scroll.as_mut().and_then(|scroll| scroll.rows.as_mut());
        if let Some(rows) = rows {
            rows.keys = Some(Rc::new(move |index| FxBuildHasher.hash_one(key(index))));
        }
        self
    }

    /// Shows how far content has scrolled at the trailing edge, while there is more than fits.
    pub fn scroll_indicator(mut self, color: Rgba) -> Self {
        if let Some(scroll) = &mut self.scroll {
            scroll.indicator = Some(color);
        }
        self
    }

    /// Enables the elastic touch response at scroll edges, on by default on iOS.
    pub fn overscroll(mut self, enabled: bool) -> Self {
        if let Some(scroll) = &mut self.scroll {
            scroll.elastic = enabled;
        }
        self
    }

    /// Has a scroll element come to rest a box at a time; a throw goes on to the next one.
    pub fn paged(mut self) -> Self {
        if let Some(scroll) = &mut self.scroll {
            scroll.paged = true;
        }
        self
    }

    /// Ties how far a scroll element has scrolled, in points, to a signal, both ways.
    pub fn position(mut self, position: Signal<f64>) -> Self {
        if let Some(scroll) = &mut self.scroll {
            scroll.position = Some(position);
        }
        self
    }

    /// Keeps one child per item, by key and in order, after the element's other children.
    pub fn each<T: 'static, K: Eq + Hash + 'static>(
        mut self,
        items: impl Fn() -> Vec<T> + 'static,
        key: impl Fn(&T) -> K + 'static,
        child: impl Fn(T) -> Element + 'static,
    ) -> Self {
        let child = Rc::new(child);
        let mut ids: FxHashMap<K, u32> = FxHashMap::default();
        let mut next = 0_u32;
        let list = move || {
            let items = items();
            let mut seen = FxHashMap::with_capacity_and_hasher(items.len(), Default::default());
            let mut list: KeyedList = Vec::with_capacity(items.len());
            for item in items {
                let key = key(&item);
                if seen.contains_key(&key) {
                    continue;
                }
                let id = match ids.get(&key) {
                    Some(id) => {
                        list.push((*id, None));
                        *id
                    }
                    None => {
                        let child = Rc::clone(&child);
                        list.push((next, Some(Box::new(move || child(item)))));
                        next += 1;
                        next - 1
                    }
                };
                seen.insert(key, id);
            }
            ids = seen;
            list
        };
        self.keyed = Some(KeyedSpec {
            list: Box::new(list),
        });
        self
    }
}
