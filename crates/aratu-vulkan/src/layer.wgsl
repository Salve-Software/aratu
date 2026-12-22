// The layer being drawn, the columns it is in, and the atlas or image sampled for it.

struct Layer {
    across: vec2<f32>,
    down: vec2<f32>,
    offset: vec2<f32>,
    translate: vec2<f32>,
    pixel: f32,
    opacity: f32,
}

var<immediate> layer: Layer;
@group(0) @binding(0) var sheet: texture_2d<f32>;
@group(0) @binding(1) var sheet_sampler: sampler;
@group(1) @binding(0) var<storage, read> rects: array<vec4<f32>>;
@group(1) @binding(1) var<storage, read> styles: array<vec4<u32>>;

fn clip_of(point: vec2<f32>) -> vec4<f32> {
    let at = point + layer.offset;
    return vec4<f32>(layer.across * at.x + layer.down * at.y + layer.translate, 0.0, 1.0);
}

