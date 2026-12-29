//! Where a node goes for the offset, transform and clip of its layer, now and along a track.

use std::time::Instant;

use aratu_scene::{Layer, Placement, Rect, Track, Transform};
use objc2_core_foundation::{CGAffineTransform, CGPoint, CGRect};
use objc2_quartz_core::{CALayer, CATransform3D};

use super::nodes::bounds_of;
use crate::tracks::{self, Timing};

#[derive(Clone, Copy, PartialEq)]
pub(crate) struct NodePlacement {
    pub(crate) position: [f32; 2],
    pub(crate) transform: Transform,
}

impl NodePlacement {
    pub(super) const ORIGIN: Self = Self {
        position: [0.0, 0.0],
        transform: Transform::IDENTITY,
    };

    pub(crate) fn new(place: &Placement, corner: [f32; 2]) -> Self {
        let clip = place.clip_rect().unwrap_or_default();
        let transform = place.transform;
        let [x, y] = [0, 1].map(|axis| place.offset[axis] + corner[axis]);
        let [x, y] = transform.apply([x, y]);
        let position = [x - clip.x, y - clip.y];
        if transform.is_identity() {
            return Self {
                position,
                transform: Transform::IDENTITY,
            };
        }
        Self {
            position: [0.0, 0.0],
            transform: Transform {
                matrix: transform.matrix,
                translate: position,
            },
        }
    }
}

pub(super) fn is_turned(layer: &Layer) -> bool {
    let turns = |place: &Placement| {
        let [_, across, down, _] = place.transform.matrix;
        across != 0.0 || down != 0.0
    };
    let track = layer.track().map(Track::places).unwrap_or_default();
    turns(&layer.placement()) || track.iter().any(turns)
}

pub(crate) fn play_track(
    container: &CALayer,
    clipper: Option<&CALayer>,
    track: Option<&Track>,
    scale: f32,
    corner: [f32; 2],
) {
    let Some(track) = track.filter(|track| !track.is_over(Instant::now())) else {
        tracks::stop(container);
        if let Some(clipper) = clipper {
            tracks::stop(clipper);
        }
        return;
    };
    let timing = Timing::of(track, scale);
    let places = track.places();
    let (positions, transforms): (Vec<CGPoint>, Vec<CATransform3D>) = places
        .iter()
        .map(|place| NodePlacement::new(place, corner))
        .map(|node| (to_point(node.position), to_transform_3d(node.transform)))
        .unzip();
    let opacities: Vec<f32> = places.iter().map(|place| place.opacity).collect();
    tracks::play_positions(container, &positions, timing);
    tracks::play_transforms(container, &transforms, timing);
    tracks::play_opacities(clipper.unwrap_or(container), &opacities, timing);
    if let Some(clipper) = clipper {
        let clips: Vec<Rect> = places
            .iter()
            .map(|place| place.clip_rect().unwrap_or_default())
            .collect();
        let corners: Vec<CGPoint> = clips
            .iter()
            .map(|clip| to_point([clip.x, clip.y]))
            .collect();
        let bounds: Vec<CGRect> = clips.iter().map(|clip| bounds_of(*clip)).collect();
        tracks::play_positions(clipper, &corners, timing);
        tracks::play_bounds(clipper, &bounds, timing);
    }
}

pub(crate) fn to_affine_transform(transform: Transform) -> CGAffineTransform {
    let [a, b, c, d] = transform.matrix.map(f64::from);
    let [tx, ty] = transform.translate.map(f64::from);
    CGAffineTransform { a, b, c, d, tx, ty }
}

pub(crate) fn to_point([x, y]: [f32; 2]) -> CGPoint {
    CGPoint {
        x: f64::from(x),
        y: f64::from(y),
    }
}

fn to_transform_3d(transform: Transform) -> CATransform3D {
    let CGAffineTransform { a, b, c, d, tx, ty } = to_affine_transform(transform);
    CATransform3D {
        m11: a,
        m12: b,
        m13: 0.0,
        m14: 0.0,
        m21: c,
        m22: d,
        m23: 0.0,
        m24: 0.0,
        m31: 0.0,
        m32: 0.0,
        m33: 1.0,
        m34: 0.0,
        m41: tx,
        m42: ty,
        m43: 0.0,
        m44: 1.0,
    }
}
