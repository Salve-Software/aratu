// Each picture samples part of an image, with rounded corners.

struct Picture {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) local: vec2<f32>,
    @location(2) @interpolate(flat) bounds: vec4<f32>,
    @location(3) @interpolate(flat) half_size: vec2<f32>,
    @location(4) @interpolate(flat) radii: vec2<u32>,
    @location(5) @interpolate(flat) opacity: f32,
}

// A bit of the last word of a style: what is stretched is cut anew, not distorted.
const KEEPS_PROPORTIONS: u32 = 1u;

// The texels a picture shows, their corner and their size: once stretched, as many as fill its box.
fn source_in(box: vec2<f32>, first: vec2<f32>, size: vec2<f32>, word: u32) -> vec4<f32> {
    if (word & KEEPS_PROPORTIONS) == 0u || all(layer.stretch == vec2<f32>(0.0)) {
        return vec4<f32>(first, size);
    }
    let image = vec2<f32>(textureDimensions(sheet));
    let part = box / max(box.x / image.x, box.y / image.y);
    let corner = first + (size - part) * 0.5;
    return vec4<f32>(max(min(corner, image - part), vec2<f32>(0.0)), part);
}

@vertex
fn vs_picture(@builtin(vertex_index) vertex: u32) -> Picture {
    let rect = rect_of(vertex / 4u);
    let style = styles[vertex / 4u];
    var out: Picture;
    if rect.z <= 0.0 || rect.w <= 0.0 {
        out.clip = NOWHERE;
        return out;
    }

    let corner = corner_of(vertex);
    let texel = 1.0 / vec2<f32>(textureDimensions(sheet));
    let source = vec4<f32>(vec4<u32>(halves(style.x), halves(style.y)));
    let shown = source_in(rect.zw, source.xy, source.zw, style.w);
    let first = shown.xy;
    let size = shown.zw;
    let low = first + 0.5;
    let high = max(low, first + size - 0.5);
    let box = rect.zw * 0.5 / layer.pixel;

    out.clip = clip_of(rect.xy + corner * rect.zw);
    out.uv = (first + corner * size) * texel;
    out.local = (corner * 2.0 - 1.0) * box;
    out.bounds = vec4<f32>(low * texel, high * texel);
    out.half_size = box;
    out.radii = packed(box, radii_in(rect.zw, style.zw) / layer.pixel);
    out.opacity = layer.opacity;
    return out;
}

fn sampled(in: Picture) -> vec4<f32> {
    let uv = clamp(in.uv, in.bounds.xy, in.bounds.zw);
    let color = textureSample(sheet, sheet_sampler, uv) * in.opacity;
    let radius = radius_near(in.radii, in.local);
    if radius <= 0.0 {
        if radius == 0.0 {
            return color;
        }
        return color * clamp(0.5 - distance_past_all(in.half_size, in.radii, in.local), 0.0, 1.0);
    }
    return color * clamp(0.5 - distance_past(in.half_size, radius, in.local), 0.0, 1.0);
}

@fragment
fn fs_picture(in: Picture) -> @location(0) vec4<f32> {
    return sampled(in);
}

@fragment
fn fs_picture_in_corners(in: Picture) -> @location(0) vec4<f32> {
    return sampled(in) * kept_at(in.clip.xy);
}
