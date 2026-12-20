// Each glyph is one instance of four vertices that samples the coverage in the atlas.

struct Layer {
    scale: vec2<f32>,
    offset: vec2<f32>,
    pixel: f32,
    opacity: f32,
    translate: vec2<f32>,
    matrix: vec4<f32>,
}

fn transformed(point: vec2<f32>) -> vec2<f32> {
    return layer.matrix.xy * point.x + layer.matrix.zw * point.y + layer.translate;
}

@group(0) @binding(0) var<uniform> layer: Layer;
@group(1) @binding(0) var atlas: texture_2d<f32>;
@group(1) @binding(1) var atlas_sampler: sampler;

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) texel: vec2<f32>,
    @location(1) @interpolate(flat) color: vec4<f32>,
}

@vertex
fn vs_main(
    @builtin(vertex_index) index: u32,
    @location(0) rect: vec4<f32>,
    @location(1) region: vec4<u32>,
    @location(2) color: vec4<f32>,
) -> VertexOutput {
    var out: VertexOutput;
    if rect.z <= 0.0 || rect.w <= 0.0 {
        out.clip = vec4<f32>(-2.0, -2.0, 0.0, 1.0);
        return out;
    }

    let corner = vec2<f32>(f32(index & 1u), f32((index >> 1u) & 1u));
    let position = transformed(rect.xy + corner * rect.zw + layer.offset);

    out.clip = vec4<f32>(position * layer.scale + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
    out.texel = vec2<f32>(region.xy) + corner * vec2<f32>(region.zw);
    out.color = vec4<f32>(color.rgb * color.a, color.a) * layer.opacity;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let uv = in.texel / vec2<f32>(textureDimensions(atlas));
    return in.color * textureSample(atlas, atlas_sampler, uv).r;
}
