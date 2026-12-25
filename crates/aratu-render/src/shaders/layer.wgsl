// The layer being drawn, the columns it is in, and the atlas or image sampled for it.

struct Layer {
    across: vec2<f32>,
    down: vec2<f32>,
    offset: vec2<f32>,
    translate: vec2<f32>,
    pixel: f32,
    opacity: f32,
    stretch: vec2<f32>,
    arcs_x: vec4<f32>,
    arcs_y: vec4<f32>,
    radii: vec4<f32>,
    even: vec2<f32>,
}

var<immediate> layer: Layer;
@group(0) @binding(0) var sheet: texture_2d<f32>;
@group(0) @binding(1) var sheet_sampler: sampler;
@group(1) @binding(0) var<storage, read> rects: array<vec4<f32>>;
@group(1) @binding(1) var<storage, read> styles: array<vec4<u32>>;

// The box in a slot, as wide and as tall as the layer makes it; a slot that is free has none.
fn rect_of(slot: u32) -> vec4<f32> {
    let rect = rects[slot];
    let is_free = all(rect.zw <= vec2<f32>(0.0));
    return vec4<f32>(rect.xy, select(rect.zw + layer.stretch, vec2<f32>(0.0), is_free));
}

// A layer may be scaled by more across than down. Its corners, lines and blurs grow by the smaller of
// both, as `pixel` has it, and `evened` lengths by what is left of the other.
fn evened(points: vec2<f32>) -> vec2<f32> {
    return points * layer.even;
}

fn unevened(points: vec2<f32>) -> vec2<f32> {
    return points / layer.even;
}

fn clip_of(point: vec2<f32>) -> vec4<f32> {
    let at = point + layer.offset;
    return vec4<f32>(layer.across * at.x + layer.down * at.y + layer.translate, 0.0, 1.0);
}

// How much of a pixel the round corners of the clip leave. Each arc is in the place of its corner:
// top left, top right, bottom left and bottom right.
fn kept_at(pixel: vec2<f32>) -> f32 {
    let zero = vec4<f32>(0.0);
    let across = max((pixel.x - layer.arcs_x) * vec4<f32>(-1.0, 1.0, -1.0, 1.0), zero);
    let down = max((pixel.y - layer.arcs_y) * vec4<f32>(-1.0, -1.0, 1.0, 1.0), zero);
    let kept = clamp(layer.radii + 0.5 - sqrt(across * across + down * down), zero, zero + 1.0);
    return min(min(kept.x, kept.y), min(kept.z, kept.w));
}
