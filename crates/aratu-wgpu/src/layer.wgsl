// The layer being drawn, its columns, and the atlas or image sampled for it.

struct Layer {
    scale: vec2<f32>,
    offset: vec2<f32>,
    pixel: f32,
    opacity: f32,
    translate: vec2<f32>,
    matrix: vec4<f32>,
}

@group(0) @binding(0) var<uniform> layer: Layer;
@group(1) @binding(0) var<storage, read> rects: array<vec4<f32>>;
@group(1) @binding(1) var<storage, read> styles: array<vec4<u32>>;
@group(2) @binding(0) var sheet: texture_2d<f32>;
@group(2) @binding(1) var sheet_sampler: sampler;

fn clip_of(point: vec2<f32>) -> vec4<f32> {
    let at = point + layer.offset;
    let moved = layer.matrix.xy * at.x + layer.matrix.zw * at.y + layer.translate;
    return vec4<f32>(moved * layer.scale + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
}

