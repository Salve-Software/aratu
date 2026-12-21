// Each glyph is one instance of four vertices that samples the coverage in the atlas.

struct Layer {
    across: vec2<f32>,
    down: vec2<f32>,
    offset: vec2<f32>,
    translate: vec2<f32>,
    pixel: f32,
    opacity: f32,
}

var<immediate> layer: Layer;

@group(0) @binding(0) var atlas: texture_2d<f32>;
@group(0) @binding(1) var atlas_sampler: sampler;

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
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

    let corner = vec2<f32>(f32(index & 1u), f32(index >> 1u));
    let point = rect.xy + layer.offset + corner * rect.zw;
    let clip = layer.across * point.x + layer.down * point.y + layer.translate;
    let texel = vec2<f32>(region.xy) + corner * vec2<f32>(region.zw);

    out.clip = vec4<f32>(clip, 0.0, 1.0);
    out.uv = texel / vec2<f32>(textureDimensions(atlas));
    out.color = vec4<f32>(color.rgb * color.a, color.a) * layer.opacity;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    return in.color * textureSample(atlas, atlas_sampler, in.uv).r;
}
