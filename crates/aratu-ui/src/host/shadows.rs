//! The shadows of an element. Each is a quad of its own, in the order that they are painted in.

use aratu_scene::{QuadId, QuadStyle, Radii, Rect};
use smallvec::SmallVec;

use super::Host;
use super::few::sort_few;
use crate::element::decoration::{CastBy, Shadow};
use crate::element::props::Prop;

pub(super) struct Cast {
    pub(super) quad: QuadId,
    pub(super) by: CastBy,
    pub(super) shadow: Shadow,
}

impl Cast {
    pub(super) fn style(&self, radii: Radii) -> QuadStyle {
        style_of_cast(self.by, self.shadow, radii)
    }

    pub(super) fn outside_of(&self, rect: Rect) -> Rect {
        let Shadow { offset, spread, .. } = self.shadow;
        let [x, y] = offset;
        let (across, down) = (rect.w + 2.0 * spread, rect.h + 2.0 * spread);
        if rect.w > 0.0 && rect.h > 0.0 && across > 0.0 && down > 0.0 {
            Rect::new(rect.x + x - spread, rect.y + y - spread, across, down)
        } else {
            Rect::default()
        }
    }
}

pub(super) fn style_of_cast(by: CastBy, shadow: Shadow, radii: Radii) -> QuadStyle {
    let Shadow {
        color,
        blur,
        offset,
        spread,
    } = shadow;
    match by {
        CastBy::Box => {
            let wider = |radius: f32| {
                if radius > 0.0 {
                    (radius + spread).max(0.0)
                } else {
                    0.0
                }
            };
            QuadStyle::shadow(color, blur).with_radii(radii.map(wider))
        }
        CastBy::Hole => QuadStyle::inner_shadow(color, blur, offset, spread).with_radii(radii),
        CastBy::Shape => QuadStyle::default(),
    }
}

// Of those by the same, the first one goes over the others, as in CSS.
pub(super) fn sort_as_painted(shadows: &mut SmallVec<[(CastBy, Prop<Shadow>); 1]>) {
    if shadows.len() > 1 {
        shadows.reverse();
        sort_few(shadows, |(one, _), (other, _)| one < other);
    }
}

impl Host {
    pub(super) fn has_shadow_around(&self, node: usize) -> bool {
        let trim = self.boxes.decorations.get(node);
        trim.is_some_and(|trim| trim.casts.iter().any(|cast| cast.by != CastBy::Hole))
    }

    pub(super) fn set_shadow(&mut self, (node, at): (usize, usize), shadow: Shadow) {
        let trim = self.boxes.decorations.get_mut(node);
        if let Some(cast) = trim.and_then(|trim| trim.casts.get_mut(at))
            && cast.shadow != shadow
        {
            cast.shadow = shadow;
            let changed = match cast.by {
                CastBy::Shape => &mut self.pictures.changed,
                CastBy::Box | CastBy::Hole => &mut self.boxes.changed_decorations,
            };
            changed.push(node);
        }
    }

    fn shadows_of_shape(&self, node: usize) -> impl Iterator<Item = &Shadow> {
        let trim = self.boxes.decorations.get(node).into_iter();
        let casts = trim.flat_map(|trim| trim.casts_by(CastBy::Shape));
        casts.map(|cast| &cast.shadow)
    }

    pub(super) fn blurs_of_shape(&self, node: usize) -> Vec<f32> {
        let shadows = self.shadows_of_shape(node);
        shadows.map(|shadow| shadow.blur.max(0.0)).collect()
    }

    pub(super) fn reach_of_shape(&self, node: usize) -> f32 {
        let shadows = self.shadows_of_shape(node);
        let reach = shadows
            .map(|Shadow { blur, offset, .. }| 1.5 * blur + offset[0].abs().max(offset[1].abs()));
        reach.fold(0.0, f32::max)
    }
}
