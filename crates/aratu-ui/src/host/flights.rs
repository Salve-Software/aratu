//! The way of a shared element from the place of the one it replaces to its own, and back.

use aratu_scene::{Placement, Rect, Transform};

use super::Host;
use crate::transition::Presence;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Origin {
    Element(usize),
    Place(Rect),
}

pub(super) struct Flight {
    pub(super) from: Origin,
    pub(super) around: usize,
    pub(super) progress: f32,
}

impl Flight {
    pub(super) fn is_over(&self) -> bool {
        self.progress == 1.0
    }
}

pub(super) struct Settled {
    pub(super) place: Rect,
    opacity: f32,
}

struct Stand {
    shift: [f32; 2],
    transform: Transform,
    opacity: f32,
}

impl Host {
    pub(super) fn set_progress(&mut self, pane: usize, progress: f32) {
        if let Some(flight) = &mut self.panes[pane].flight
            && flight.progress != progress
        {
            flight.progress = progress;
            self.place_again(pane);
        }
    }

    pub(super) fn is_in_flight(&self, pane: usize) -> bool {
        let flight = &self.panes[pane].flight;
        flight.as_ref().is_some_and(|flight| !flight.is_over())
    }

    // Where the pane is in another once the transitions between them are over.
    fn stand(&self, index: usize, around: usize) -> Stand {
        if index == around || index == 0 {
            return Stand {
                shift: [0.0, 0.0],
                transform: Transform::IDENTITY,
                opacity: 1.0,
            };
        }
        let pane = &self.panes[index];
        let mut stand = self.stand(pane.parent, around);
        if pane.presence.is_some() {
            return stand;
        }
        let [x, y] = self.shift_in_parent(index);
        stand.shift = [stand.shift[0] + x, stand.shift[1] + y];
        stand.opacity *= pane.opacity.clamp(0.0, 1.0);
        if let Some((turn, node)) = pane.transform_values.zip(pane.carried)
            && (turn.scale, turn.radians) != ([1.0, 1.0], 0.0)
        {
            let frame = self.nodes.frames[node];
            let pivot = [
                frame.x + frame.w / 2.0 + stand.shift[0],
                frame.y + frame.h / 2.0 + stand.shift[1],
            ];
            let own = Transform::around_axes(pivot, turn.scale, turn.radians);
            stand.transform = own.then(&stand.transform);
        }
        stand
    }

    fn shift_in_parent(&self, index: usize) -> [f32; 2] {
        let pane = &self.panes[index];
        if pane.flight.is_some() {
            return pane.shift();
        }
        let ([x, y], outer) = (pane.place.offset, self.panes[pane.parent].place.offset);
        [x - outer[0], y - outer[1]]
    }

    pub(super) fn settled(&self, node: usize, around: usize) -> Settled {
        let stand = self.stand(self.panes.moved.get(node).unwrap_or(around), around);
        let frame = self.painted_frame(node);
        let [x, y] = stand.shift;
        Settled {
            place: stand.transform.bounds(frame.at(frame.x + x, frame.y + y)),
            opacity: stand.opacity,
        }
    }

    pub(super) fn origin_in(&self, origin: Origin, around: usize) -> Settled {
        match origin {
            Origin::Place(place) => Settled {
                place,
                opacity: 1.0,
            },
            Origin::Element(node) => {
                let own = self
                    .panes
                    .moved
                    .get(node)
                    .filter(|own| self.is_in_flight(*own));
                let drawn =
                    own.map(|own| self.to_window_rect(own, self.stretched_box(node, self.view.2)));
                let settled = self.settled(node, around);
                let place = drawn.and_then(|drawn| self.to_content_rect(around, drawn));
                Settled {
                    place: place.unwrap_or(settled.place),
                    ..settled
                }
            }
        }
    }

    pub(super) fn to_content_rect(&self, pane: usize, shown: Rect) -> Option<Rect> {
        let [x, y] = self.to_content(pane, [shown.x, shown.y])?;
        let [right, bottom] = self.to_content(pane, [shown.x + shown.w, shown.y + shown.h])?;
        Some(Rect::new(x, y, right - x, bottom - y))
    }

    pub(super) fn presences_within(&self, pane: usize, around: usize) -> Vec<Presence> {
        let outward = |pane: &usize| Some(self.panes[*pane].parent);
        let between = std::iter::successors(Some(pane), outward)
            .take_while(|pane| *pane != around && *pane != 0);
        between
            .filter_map(|pane| self.panes[pane].presence.clone())
            .collect()
    }

    pub(super) fn fly(&mut self, index: usize, scale: f32, at_rest: bool) -> [f32; 2] {
        let pane = &self.panes[index];
        let flight = pane.flight.as_ref().filter(|flight| !flight.is_over());
        let Some((flight, node)) = flight.zip(pane.carried) else {
            return [0.0, 0.0];
        };
        let (around, progress) = (flight.around, flight.progress);
        let from = self.origin_in(flight.from, around);
        let to = self.settled(node, around);
        let between = |from: f32, to: f32| from + (to - from) * progress;
        let edge = |from: f32, to: f32| {
            let at = between(from, to);
            if at_rest {
                (at * scale).round() / scale
            } else {
                at
            }
        };
        let (left, top) = (
            edge(from.place.x, to.place.x),
            edge(from.place.y, to.place.y),
        );
        let (width, height) = (
            edge(from.place.w, to.place.w).max(0.0),
            edge(from.place.h, to.place.h).max(0.0),
        );
        let opacity = between(from.opacity, to.opacity).clamp(0.0, 1.0);
        let frame = self.painted_frame(node);
        let outer = self.panes[around].place;
        let left = if self.starts_at_right(node) {
            left + width - frame.w
        } else {
            left
        };
        let pane = &mut self.panes[index];
        let goes_farther = pane.widen_stride([left - to.place.x, top - to.place.y]);
        let [x, y] = outer.offset;
        pane.place = Placement {
            offset: [x + left - frame.x, y + top - frame.y],
            opacity: if pane.is_replaced {
                pane.place.opacity
            } else {
                outer.opacity * opacity
            },
            ..outer
        };
        if goes_farther {
            self.forget_spreads_around(index);
        }
        [width - frame.w, height - frame.h]
    }
}
