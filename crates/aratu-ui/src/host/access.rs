use std::cell::Cell;
use std::rc::Rc;

use aratu_layout::Axis;
use aratu_reactive::{Effect, effect, unowned, untrack};
use aratu_scene::{Rect, Transform};
use aratu_shell::{Access, AccessAction, AccessField, AccessScroll, AccessState, Role};
use rustc_hash::FxHashMap;

use super::fields::field::Field;
use super::flush::intersection;
use super::focus_ring::FocusRing;
use super::gestures::handlers::{NamedAction, call, tap};
use super::kept::{Hooks, hooks};
use super::links::{LinkRef, id_of_part, part_from_id, tap_link};
use super::nodes::NodeRef;
use super::panes::Pane;
use super::rows::Rows;
use super::text_input::apply_outcome;
use super::way::{BOTH_AXES, Way};
use super::{Host, keeping_rest, read, with};
use crate::clock;
use crate::element::access::AccessSpec;
use crate::element::props::Prop;
use crate::headless::device::on_test_phone;
use crate::heights::cells::Span;
use crate::phrases::Phrase;
use crate::rich::OBJECT;
use crate::system::{System, system};
use crate::tape::fact;

#[derive(Clone, Copy)]
pub(super) struct AccessContext {
    offset: [f32; 2],
    clip: Option<Rect>,
    near: Option<Rect>,
    transform: Transform,
    row: u64,
    index: Option<u32>,
    column: Option<u32>,
    scroller: Option<usize>,
    is_in_control: bool,
}

const PAGE_FRACTION: f32 = 0.85;

fn is_control(role: Role) -> bool {
    role.takes_taps() || matches!(role, Role::TextField | Role::NativeView(_))
}

fn name_of(role: Role) -> &'static str {
    match role {
        Role::Link => Phrase::Link.text(),
        Role::Tab => Phrase::Tab.text(),
        _ => "",
    }
}

impl AccessContext {
    pub(super) const SCREEN: Self = Self {
        offset: [0.0, 0.0],
        clip: None,
        near: None,
        transform: Transform::IDENTITY,
        row: 0,
        index: None,
        column: None,
        scroller: None,
        is_in_control: false,
    };

    pub(super) fn bounds(&self, frame: Rect) -> Rect {
        let [x, y] = self.offset;
        self.transform.bounds(frame.at(frame.x + x, frame.y + y))
    }

    pub(super) fn clip(&self) -> Option<Rect> {
        self.clip
    }

    pub(super) fn visible_part(&self, frame: Rect) -> Option<Rect> {
        if frame.w <= 0.0 || frame.h <= 0.0 {
            return None;
        }
        let bounds = self.bounds(frame);
        let visible = self.clip.map_or(bounds, |clip| intersection(bounds, clip));
        (visible.w > 0.0 && visible.h > 0.0).then_some(visible)
    }

    fn whole(&self, frame: Rect) -> Option<Rect> {
        (frame.w > 0.0 && frame.h > 0.0).then(|| self.bounds(frame))
    }

    fn part_to_read(&self, frame: Rect) -> Option<Rect> {
        let is_near = |bounds: &Rect| {
            let near = self.near.map(|near| intersection(near, *bounds));
            near.is_some_and(|near| near.w > 0.0 && near.h > 0.0)
        };
        let seen = self.visible_part(frame);
        seen.or_else(|| Some(self.bounds(frame)).filter(is_near))
    }
}

fn with_a_page_around(view: Rect, pane: &Pane) -> Rect {
    let page = |axis: Axis| {
        let is_along = pane.way_along(axis).is_some();
        if is_along {
            axis.component(view.w, view.h)
        } else {
            0.0
        }
    };
    let [across, down] = BOTH_AXES.map(page);
    let (width, height) = (view.w + 2.0 * across, view.h + 2.0 * down);
    Rect::new(view.x - across, view.y - down, width, height)
}

pub(super) fn scroll_state(pane: &Pane, way: &Way, is_mirrored: bool) -> Option<AccessScroll> {
    let is_first = way.axis == pane.way.axis;
    let can_be_pulled = is_first && pane.pull.is_some();
    let heights = pane.rows.as_ref().filter(|_| is_first);
    let heights = heights.map(|rows| &rows.heights);
    let number = |count: usize| u32::try_from(count).unwrap_or(u32::MAX);
    (way.travel.is_any() || can_be_pulled).then(|| AccessScroll {
        horizontal: way.axis == Axis::Horizontal,
        is_mirrored,
        scrolled: way.travel.clamp(way.scrolled) - way.travel.least,
        extent: way.travel.length(),
        can_be_pulled,
        rows: heights.map(|heights| number(heights.count_lines())),
        columns: heights.map_or(1, |heights| number(heights.columns())),
    })
}

#[cfg(test)]
thread_local! {
    pub(super) static READS_AHEAD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

// VoiceOver goes on to what is below the edge of a list by itself, and TalkBack asks for a page.
fn reads_ahead() -> bool {
    #[cfg(test)]
    if READS_AHEAD.get() {
        return true;
    }
    system() == System::Iphone
}

#[derive(Default)]
pub(super) struct AccessibilityState {
    pub(super) specs: FxHashMap<usize, AccessSpec>,
    pub(super) focus_ring: FocusRing,
    pub(super) screen_changed: bool,
    pub(super) changed: bool,
    announced: Vec<String>,
    has_what_takes_no_fingers: bool,
    reads: Option<Effect>,
}

impl AccessibilityState {
    pub(super) fn describe(&mut self, node: usize, spec: AccessSpec) {
        self.has_what_takes_no_fingers |= spec.takes_no_fingers;
        self.specs.insert(node, spec);
        self.changed = true;
    }

    pub(super) fn forget(&mut self, node: usize) {
        self.changed |= self.specs.remove(&node).is_some();
    }
}

impl Host {
    pub(super) fn access_elements<const ANYWHERE: bool>(&self) -> Vec<Access> {
        let mut read = Vec::new();
        if !self.panes.all.is_empty() && self.nodes.count > 0 {
            let screen = AccessContext::SCREEN;
            if let Some(modal) = self.modal_node() {
                let context = self.context_in(self.pane_of(modal), screen);
                self.collect_access::<ANYWHERE>(modal, context, &mut read);
                return read;
            }
            self.collect_access::<ANYWHERE>(0, screen, &mut read);
            if let Some(root) = self.overlays.root() {
                let context = self.context_in(root.pane, screen);
                self.collect_access::<ANYWHERE>(root.node, context, &mut read);
            }
        }
        read
    }

    fn collect_access<const ANYWHERE: bool>(
        &self,
        node: usize,
        mut context: AccessContext,
        elements: &mut Vec<Access>,
    ) {
        if !self.is_read(node) {
            return;
        }
        if let Some(pane) = self.panes.moved.get(node) {
            context = self.context_in(pane, context);
        }
        let frame = self.nodes.frames[node];
        let visible = if ANYWHERE {
            context.whole(frame)
        } else {
            context.part_to_read(frame)
        };
        if let Some(visible) = visible
            && let Some(role) = self.role_of(node)
            && (!context.is_in_control || is_control(role))
        {
            elements.extend(self.labeled_element(node, role, visible, context));
            elements.extend(self.link_elements(node, visible, context));
            if !role.takes_taps() || self.handlers.steps.contains_key(&node) {
                return;
            }
            context.is_in_control = true;
        }
        if let Some(index) = self.panes.of_node.get(node) {
            let pane = &self.panes[index];
            let cuts = pane.node.is_some();
            if cuts && visible.is_none() {
                return;
            }
            if let Some(visible) = visible.filter(|_| cuts) {
                context.scroller = self.collect_scrolls(node, pane, visible, context, elements);
            }
            context = self.context_in(index, context);
            if let Some(rows) = &pane.rows {
                return self.collect_rows::<ANYWHERE>(rows, context, elements);
            }
        }
        for child in self.nodes.tree.children(node) {
            self.collect_access::<ANYWHERE>(child, context, elements);
        }
    }

    // What goes both ways is one that goes sideways in another that goes down.
    fn collect_scrolls(
        &self,
        node: usize,
        pane: &Pane,
        visible: Rect,
        mut context: AccessContext,
        elements: &mut Vec<Access>,
    ) -> Option<usize> {
        for way in pane.ways() {
            let Some(scroll) = scroll_state(pane, way, self.is_mirrored(node)) else {
                continue;
            };
            let mut element = self.element(node, Role::Scroll, visible, context);
            if way.axis != pane.way.axis {
                element.id = id_of_part(self.node_ref(node), 0);
            }
            context.scroller = Some(elements.len());
            elements.push(Access {
                scroll: Some(scroll),
                ..element
            });
        }
        context.scroller
    }

    fn collect_rows<const ANYWHERE: bool>(
        &self,
        rows: &Rows,
        context: AccessContext,
        elements: &mut Vec<Access>,
    ) {
        let first_row = context.row.wrapping_mul(1_000_003);
        for (index, node) in rows.in_order() {
            let column = match rows.heights.span_of(index) {
                Span::Column(column) => u32::try_from(column).ok(),
                Span::WholeLine => None,
            };
            let context = AccessContext {
                row: first_row.wrapping_add(index as u64 + 1),
                index: u32::try_from(rows.heights.line_of(index)).ok(),
                column,
                ..context
            };
            self.collect_access::<ANYWHERE>(node, context, elements);
        }
    }

    pub(super) fn element(
        &self,
        node: usize,
        role: Role,
        visible: Rect,
        context: AccessContext,
    ) -> Access {
        Access {
            id: self.node_ref(node).id(),
            row: context.row,
            frame: [visible.x, visible.y, visible.w, visible.h],
            role,
            role_name: name_of(role),
            label: String::new(),
            value: String::new(),
            hint: String::new(),
            field: None,
            scroll: None,
            scroller: context.scroller,
            state: AccessState::default(),
            actions: Vec::new(),
            index: context.index,
            column: context.column,
        }
    }

    fn labeled_element(
        &self,
        node: usize,
        role: Role,
        visible: Rect,
        context: AccessContext,
    ) -> Option<Access> {
        let label = self.given_name(node);
        let field = self.fields.by_node.get(&node);
        let field = field.filter(|field| field.is_editable());
        let (label, value, hint) = match field.filter(|_| role == Role::TextField) {
            Some(field) => {
                let (shown, value) = (field.placeholder().to_owned(), field.masked_text());
                match label.filter(|label| *label != shown) {
                    Some(label) if field.shows_placeholder() => (label, value, shown),
                    label => (label.unwrap_or(shown), value, String::new()),
                }
            }
            None => (
                label.unwrap_or_else(|| self.inner_text(node)),
                self.given_value(node).unwrap_or_default(),
                String::new(),
            ),
        };
        if label.is_empty() && !matches!(role, Role::TextField | Role::NativeView(_)) {
            return None;
        }
        let is_focused = self.fields.focused == Some(node);
        Some(Access {
            label,
            value,
            hint,
            field: field.map(|field| AccessField {
                selection: is_focused.then(|| field.selection_in_utf16()),
                secure: field.is_masked(),
                multiline: field.is_multiline(),
            }),
            state: self.access_state(node),
            actions: self.action_names(node),
            ..self.element(node, role, visible, context)
        })
    }

    fn link_elements(&self, node: usize, visible: Rect, context: AccessContext) -> Vec<Access> {
        let field = self.fields.by_node.get(&node);
        let words = field.map_or(node, |field| field.words);
        let kept = self.kept.hooks.and_then(|hooks| {
            let nodes = [node, words];
            (hooks.elements)(self, nodes, visible, context)
        });
        if let Some(elements) = kept {
            return elements;
        }
        let elements = self.links_of(words).filter_map(|(link, frame, text)| {
            let visible = intersection(context.bounds(frame), visible);
            (visible.w > 0.0 && visible.h > 0.0).then(|| Access {
                id: id_of_part(link.text, link.number),
                label: text.replace(OBJECT, ""),
                ..self.element(node, Role::Link, visible, context)
            })
        });
        elements.collect()
    }

    pub(super) fn scroller_of(&self, target: NodeRef) -> Option<usize> {
        let is_there = self.is_there(target);
        let pane = is_there
            .then(|| self.panes.of_node.get(target.node))
            .flatten();
        pane.filter(|pane| self.panes[*pane].node.is_some())
    }

    // Of two as large as each other it is the one around.
    pub(super) fn largest_in_sight(&self) -> Option<usize> {
        let elements = self.access_elements::<false>();
        let goes_down = |scroll: &AccessScroll| !scroll.horizontal;
        let down = elements
            .iter()
            .filter(|it| it.scroll.as_ref().is_some_and(goes_down));
        let area = |it: &Access| it.frame[2] * it.frame[3];
        let largest = down.reduce(|most, it| if area(it) > area(most) { it } else { most })?;
        self.scroller_of(part_from_id(largest.id).0)
    }

    fn scroll_told(&mut self, id: u64, to: impl FnOnce(&Way, f64, f32) -> f64) {
        let (target, part) = part_from_id(id);
        let Some(index) = self.scroller_of(target) else {
            return;
        };
        let pane = &self.panes[index];
        let way = part.map_or(Some(&pane.way), |_| pane.across.as_deref());
        let Some(way) = way else { return };
        let page = f64::from(self.open_view(index, way) * PAGE_FRACTION);
        let view = self.viewport_along(index, way.axis);
        let (axis, place) = (way.axis, way.travel.clamp(to(way, page, view)));
        if let Some(way) = self.panes[index].way_along_mut(axis) {
            way.momentum.stop();
            way.scrolled = place;
            self.place_again(index);
        }
    }

    pub(super) fn reveal(&mut self, target: NodeRef) {
        if !self.is_there(target) {
            return;
        }
        self.reveal_rect(self.pane_of(target.node), self.nodes.frames[target.node]);
    }

    pub(super) fn pane_of(&self, node: usize) -> usize {
        let mut around = self.ancestors(self.nodes.tree.parent(node));
        let around =
            around.find_map(|node| self.panes.of_node.get(node).or(self.panes.moved.get(node)));
        self.panes.moved.get(node).or(around).unwrap_or(0)
    }

    pub(super) fn context_in(&self, pane: usize, around: AccessContext) -> AccessContext {
        let pane = &self.panes[pane];
        let scrolls = reads_ahead() && !pane.only_clips;
        let near = match pane.node {
            None => around.near,
            Some(_) => (pane.place.clip.filter(|_| scrolls))
                .map(|clip| with_a_page_around(clip.rect, pane)),
        };
        AccessContext {
            offset: pane.place.offset,
            clip: pane.place.clip_rect(),
            near,
            transform: pane.place.transform,
            ..around
        }
    }

    fn access_state(&self, node: usize) -> AccessState {
        let spec = self.accessibility.specs.get(&node);
        let read = |of: fn(&AccessSpec) -> Option<&dyn Fn() -> bool>| {
            spec.and_then(of).map(|state| state())
        };
        AccessState {
            checked: read(|spec| spec.checked.as_deref()),
            disabled: self.is_told_as_disabled(node),
            selected: read(|spec| spec.selected.as_deref()).unwrap_or(false),
            adjustable: self.handlers.steps.contains_key(&node),
        }
    }

    // Its own, or all of what is around it up to what scrolls: a row that is swiped is in one that is
    // moved.
    fn actions_around(&self, node: usize) -> Vec<(usize, usize)> {
        let named = &self.handlers.named_actions;
        let mut found = Vec::new();
        if named.is_empty() || self.is_disabled(node) {
            return found;
        }
        for around in self.ancestors(Some(node)) {
            let is_whole = named.contains_key(&node) || self.panes.of_node.get(around).is_some();
            if !found.is_empty() && is_whole {
                break;
            }
            let own = named.get(&around).map_or(0, Vec::len);
            found.extend((0..own).map(|at| (around, at)));
        }
        found
    }

    fn action_names(&self, node: usize) -> Vec<String> {
        let actions = self.actions_around(node).into_iter();
        let actions = actions.map(|(holder, at)| &self.handlers.named_actions[&holder][at]);
        actions.map(|action| (action.name)()).collect()
    }

    pub(super) fn is_disabled(&self, node: usize) -> bool {
        untrack(|| self.is_told_as_disabled(node))
    }

    fn is_told_as_disabled(&self, node: usize) -> bool {
        self.specs_around(node).any(AccessSpec::is_disabled)
    }

    fn specs_around(&self, node: usize) -> impl Iterator<Item = &AccessSpec> {
        let around = self.ancestors(Some(node));
        around.filter_map(|node| self.accessibility.specs.get(&node))
    }

    pub(super) fn takes_no_fingers(&self, node: usize) -> bool {
        let takes_none = |spec: &AccessSpec| spec.takes_no_fingers && spec.is_disabled();
        self.accessibility.has_what_takes_no_fingers
            && untrack(|| self.specs_around(node).any(takes_none))
    }

    fn role_of(&self, node: usize) -> Option<Role> {
        let spec = self.accessibility.specs.get(&node);
        let role = spec.and_then(|spec| spec.role);
        role.or_else(|| self.default_role(node))
    }

    fn default_role(&self, node: usize) -> Option<Role> {
        let field = self.fields.by_node.get(&node);
        if let Some(number) = self.native_views.number(node) {
            Some(Role::NativeView(number))
        } else if field.is_some_and(Field::is_editable) {
            Some(Role::TextField)
        } else if self.handlers.taps.contains_key(&node) || self.handlers.steps.contains_key(&node)
        {
            Some(Role::Button)
        } else if field.is_some() || self.labels.of_node.get(node).is_some() {
            Some(Role::Text)
        } else {
            let spec = self.accessibility.specs.get(&node);
            let is_named = spec.is_some_and(|spec| spec.label.is_some());
            let is_picture = self.pictures.of_node.get(node).is_some();
            let is_read = is_named || is_picture && !self.texts_on(node).is_empty();
            is_read.then_some(if is_picture { Role::Image } else { Role::Text })
        }
    }

    pub(super) fn given_name(&self, node: usize) -> Option<String> {
        let label = self.accessibility.specs.get(&node)?.label.as_ref()?;
        Some(match label {
            Prop::Fixed(label) => label.clone(),
            Prop::Reactive(read) => read(),
        })
    }

    fn given_value(&self, node: usize) -> Option<String> {
        let value = self.accessibility.specs.get(&node)?.value.as_ref()?;
        Some(value())
    }

    pub(super) fn is_read(&self, node: usize) -> bool {
        let spec = self.accessibility.specs.get(&node);
        let is_hidden = spec.is_some_and(|spec| spec.hidden);
        let own = self.panes.moved.get(node);
        let is_seen = own.is_none_or(|own| self.panes[own].place.opacity > 0.0);
        !is_hidden && is_seen && !self.masks.holds(node)
    }

    pub(super) fn inner_text(&self, node: usize) -> String {
        let mut texts = Vec::new();
        let mut pending = vec![node];
        while let Some(at) = pending.pop() {
            if at != node {
                if !self.is_read(at) || self.role_of(at).is_some_and(is_control) {
                    continue;
                }
                if let Some(name) = self.given_name(at) {
                    texts.push(name);
                    texts.extend(self.given_value(at));
                    continue;
                }
            }
            let shown = self.nodes.frames[at];
            texts.extend(self.texts_on(at).into_iter().map(str::to_owned));
            let label = self
                .labels
                .of_node
                .get(at)
                .and_then(|label| self.labels.all[label].as_ref());
            if let Some(label) = label.filter(|_| shown.w > 0.0 && shown.h > 0.0) {
                let words = label.paragraph.text();
                texts.push(if label.paragraph.has_spans() {
                    words.replace(OBJECT, "")
                } else {
                    words.to_owned()
                });
            }
            texts.extend((at != node).then(|| self.given_value(at)).flatten());
            let first = pending.len();
            pending.extend(self.nodes.tree.children(at));
            pending[first..].reverse();
        }
        texts.retain(|text| !text.is_empty());
        texts.join(", ")
    }

    pub(super) fn activate(&mut self, target: NodeRef) -> bool {
        let node = target.node;
        if !self.is_there(target) || self.is_disabled(node) {
            return false;
        }
        if let Some(field) = self.fields.by_node.get(&node) {
            if field.is_editable() {
                self.focus_field(node);
            }
            return false;
        }
        let is_adjusted = self.handlers.steps.contains_key(&node);
        self.handlers.taps.contains_key(&node) && !is_adjusted
    }
}

// What only a reader is told of changes nothing on the screen, so an effect sees it change.
pub(crate) fn elements() -> Vec<Access> {
    stop_following_reads();
    let told = Rc::new(Cell::new(None));
    let first = Rc::clone(&told);
    let mut is_told = false;
    let reads = unowned(|| {
        effect(move || {
            if std::mem::replace(&mut is_told, true) {
                with(|host| host.accessibility.changed = true);
            } else {
                first.set(Some(read(Host::access_elements::<false>)));
            }
        })
    });
    keeping_rest(|host| host.accessibility.reads = Some(reads));
    told.take().expect("an effect runs at once")
}

// Also those that are out of sight, each with all of its frame.
pub(crate) fn elements_anywhere() -> Vec<Access> {
    read(Host::access_elements::<true>)
}

pub(crate) fn stop_following_reads() {
    if let Some(reads) = keeping_rest(|host| host.accessibility.reads.take()) {
        reads.dispose();
    }
}

pub(crate) fn perform(id: u64, action: AccessAction) {
    let (target, part) = part_from_id(id);
    match action {
        AccessAction::Activate => {
            if let Some(number) = part {
                let is_told = |hooks: &Hooks| (hooks.tap_told)(target, number);
                if !hooks().is_some_and(is_told) {
                    tap_link(LinkRef {
                        text: target,
                        number,
                    });
                }
            } else if with(|host| host.activate(target)) {
                tap(target);
            }
        }
        AccessAction::ScrollBackward => {
            let pulled = read(|host| host.pull_at_start(target)).filter(|_| part.is_none());
            if let Some((told, distance)) = pulled {
                told.set(distance);
                told.set(0.0);
            } else {
                with(|host| host.scroll_told(id, |way, page, view| way.after(-page, view)));
            }
        }
        AccessAction::ScrollForward => {
            with(|host| host.scroll_told(id, Way::after));
        }
        AccessAction::ScrollTo(place) => {
            with(|host| host.scroll_told(id, |way, _, _| way.travel.least + place));
        }
        AccessAction::Reveal => with(|host| host.reveal(target)),
        AccessAction::Adjust(up) => {
            if read(|host| host.is_alive(target) && !host.is_disabled(target.node)) {
                call(target, |host| &mut host.handlers.steps, |step| step(up));
            }
        }
        AccessAction::Perform(index) => {
            let action = read(|host| {
                let is_there = host.is_there(target);
                let action = host.actions_around(target.node).into_iter().nth(index);
                let action = action.filter(|_| is_there);
                action.map(|(holder, at)| (host.node_ref(holder), at))
            });
            if let Some((holder, at)) = action {
                let run = |actions: &mut Vec<NamedAction>| {
                    if let Some(action) = actions.get_mut(at) {
                        (action.run)();
                    }
                };
                call(holder, |host| &mut host.handlers.named_actions, run);
            }
        }
        AccessAction::SetFocusRing { color, width } => {
            with(|host| host.set_focus_ring(target, color, width));
        }
        AccessAction::SetText(text) => {
            let edited = with(|host| host.replace_text(target, &text));
            apply_outcome(edited);
        }
    }
}

pub(crate) fn announce_screen() {
    with(|host| host.accessibility.screen_changed = true);
}

/// Has a screen reader say what a person who looks at the screen would notice, such as that a message
/// was sent. A `toast` does it by itself. Nothing is said while no screen reader is on.
pub fn announce(text: impl Into<String>) {
    let text = text.into();
    if clock::is_overridden() {
        with(|host| host.accessibility.announced.push(text));
    } else {
        aratu_shell::announce(&text);
    }
}

#[derive(Default)]
struct ScreenReader {
    is_on: bool,
}

/// Returns whether a screen reader is on, such as VoiceOver or TalkBack. Who uses one needs longer to get to
/// what goes away by itself. A `toast` with a button stays longer then.
pub fn is_screen_reader_on() -> bool {
    if clock::is_of_test() {
        on_test_phone(|reader: &mut ScreenReader| reader.is_on)
    } else {
        fact(|| "screen reader".into(), aratu_shell::is_screen_reader_on)
    }
}

pub(crate) fn set_screen_reader_in_test(is_on: bool) {
    on_test_phone(|reader: &mut ScreenReader| reader.is_on = is_on);
}

pub(crate) fn disabled_changed() {
    with(|host| {
        let focused = host.fields.focused;
        if focused.is_some_and(|field| host.is_disabled(field)) {
            host.leave_field();
        }
        host.look_for_another_next_field();
    });
}

pub(crate) fn take_announced() -> Vec<String> {
    with(|host| std::mem::take(&mut host.accessibility.announced))
}
