// Each glyph samples its coverage in the atlas.

struct Glyph {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) color: vec4<f32>,
}

@vertex
fn vs_glyph(@builtin(vertex_index) vertex: u32) -> Glyph {
    let rect = rect_of(vertex / 4u);
    let style = styles[vertex / 4u];
    var out: Glyph;
    if rect.z <= 0.0 || rect.w <= 0.0 {
        out.clip = NOWHERE;
        return out;
    }

    let corner = corner_of(vertex);
    let texel = vec2<f32>(halves(style.x)) + corner * vec2<f32>(halves(style.y));
    out.clip = clip_of(rect.xy + corner * rect.zw);
    out.uv = texel / vec2<f32>(textureDimensions(sheet));
    out.color = premultiplied(unpack4x8unorm(style.z)) * layer.opacity;
    return out;
}

@fragment
fn fs_glyph(in: Glyph) -> @location(0) vec4<f32> {
    return in.color * textureSample(sheet, sheet_sampler, in.uv).r;
}

@fragment
fn fs_glyph_in_corners(in: Glyph) -> @location(0) vec4<f32> {
    return in.color * textureSample(sheet, sheet_sampler, in.uv).r * kept_at(in.clip.xy);
}
