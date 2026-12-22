// Each glyph is one instance of four vertices that samples the coverage in the atlas.

struct Glyph {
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
) -> Glyph {
    var out: Glyph;
    if rect.z <= 0.0 || rect.w <= 0.0 {
        out.clip = vec4<f32>(-2.0, -2.0, 0.0, 1.0);
        return out;
    }

    let corner = corner_of(index);
    let texel = vec2<f32>(region.xy) + corner * vec2<f32>(region.zw);
    out.clip = clip_of(rect.xy + corner * rect.zw);
    out.uv = texel / vec2<f32>(textureDimensions(sheet));
    out.color = premultiplied(color) * layer.opacity;
    return out;
}

@fragment
fn fs_main(in: Glyph) -> @location(0) vec4<f32> {
    return in.color * textureSample(sheet, sheet_sampler, in.uv).r;
}
