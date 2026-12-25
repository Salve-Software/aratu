//! The shadows of an element. Those outside are painted under its box, and those inside over it.

use aratu_scene::{LayerId, QuadId, QuadStyle, Radii, Rect, Scene};

use super::Host;
use super::bindings::Binding;
use crate::element::decoration::Shadow;
use crate::element::props::Prop;

pub(super) struct Cast {
    pub(super) quad: QuadId,
    pub(super) is_inside: bool,
    shadow: Shadow,
}

impl Cast {
    pub(super) fn look(&self, (rect, radii): (Rect, Radii)) -> (Rect, QuadStyle) {
        let Shadow {
            color,
            blur,
            offset,
            spread,
        } = self.shadow;
        if self.is_inside {
            let style = QuadStyle::inner_shadow(color, blur, offset, spread);
            return (rect, style.with_radii(radii));
        }
        let wider = |radius: f32| {
            if radius > 0.0 {
                (radius + spread).max(0.0)
            } else {
                0.0
            }
        };
        let style = QuadStyle::shadow(color, blur).with_radii(radii.map(wider));
        (cast_outside(rect, offset, spread), style)
    }
}

fn cast_outside(rect: Rect, [x, y]: [f32; 2], spread: f32) -> Rect {
    let (across, down) = (rect.w + 2.0 * spread, rect.h + 2.0 * spread);
    if rect.w > 0.0 && rect.h > 0.0 && across > 0.0 && down > 0.0 {
        Rect::new(rect.x + x - spread, rect.y + y - spread, across, down)
    } else {
        Rect::default()
    }
}

impl Host {
    // The first one goes over the others, as in CSS.
    pub(super) fn add_shadows(
        &mut self,
        scene: &mut Scene,
        (layer, node): (LayerId, usize),
        (shadows, is_inside): (impl DoubleEndedIterator<Item = Prop<Shadow>>, bool),
        bindings: &mut Vec<Binding>,
    ) {
        for shadow in shadows.rev() {
            let (shadow, read) = shadow.split(Shadow::default());
            let quad = self.paint_quad(scene, layer, node, (Rect::default(), QuadStyle::default()));
            let Some(trim) = self.boxes.decorations.get_mut(&node) else {
                return;
            };
            let at = trim.shadows.len();
            bindings.extend(read.map(|read| Binding::Shadow((node, at), read)));
            trim.shadows.push(Cast {
                quad,
                is_inside,
                shadow,
            });
        }
    }

    pub(super) fn has_shadow_outside(&self, node: usize) -> bool {
        let trim = self.boxes.decorations.get(&node);
        trim.is_some_and(|trim| trim.shadows.iter().any(|cast| !cast.is_inside))
    }

    pub(super) fn set_shadow(&mut self, (node, at): (usize, usize), shadow: Shadow) {
        let trim = self.boxes.decorations.get_mut(&node);
        if let Some(cast) = trim.and_then(|trim| trim.shadows.get_mut(at))
            && cast.shadow != shadow
        {
            cast.shadow = shadow;
            self.boxes.changed_decorations.push(node);
        }
    }
}
