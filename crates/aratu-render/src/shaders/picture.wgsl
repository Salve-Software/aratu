// Each picture samples part of an image, with rounded corners.

struct Picture {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) local: vec2<f32>,
    @location(2) @interpolate(flat) bounds: vec4<f32>,
    @location(3) @interpolate(flat) inner: vec2<f32>,
    @location(4) @interpolate(flat) reach: f32,
    @location(5) @interpolate(flat) opacity: f32,
    @location(6) @interpolate(flat) square: u32,
}

// A bit of the looks: what is stretched is cut anew, not distorted.
const KEEPS_PROPORTIONS: u32 = 256u;

// The texels a picture shows, their corner and their size: once stretched, as many as fill its box.
fn source_in(box: vec2<f32>, first: vec2<f32>, size: vec2<f32>, looks: u32) -> vec4<f32> {
    if (looks & KEEPS_PROPORTIONS) == 0u || all(layer.stretch == vec2<f32>(0.0)) {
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
    let round = halves(style.w);
    let texel = 1.0 / vec2<f32>(textureDimensions(sheet));
    let source = vec4<f32>(vec4<u32>(halves(style.x), halves(style.y)));
    let shown = source_in(rect.zw, source.xy, source.zw, round.y);
    let first = shown.xy;
    let size = shown.zw;
    let low = first + 0.5;
    let high = max(low, first + size - 0.5);
    let box = rect.zw * 0.5 / layer.pixel;
    let radius = min(f32(round.x) / PARTS / layer.pixel, min(box.x, box.y));

    out.clip = clip_of(rect.xy + corner * rect.zw);
    out.uv = (first + corner * size) * texel;
    out.local = (corner * 2.0 - 1.0) * box;
    out.bounds = vec4<f32>(low * texel, high * texel);
    out.inner = box - radius;
    out.reach = select(0.0, radius + 0.5, radius > 0.0);
    out.opacity = layer.opacity;
    out.square = round.y;
    return out;
}

fn sampled(in: Picture) -> vec4<f32> {
    let uv = clamp(in.uv, in.bounds.xy, in.bounds.zw);
    let color = textureSample(sheet, sheet_sampler, uv) * in.opacity;
    if in.reach == 0.0 || is_square(in.square, in.local) {
        return color;
    }
    let distance = length(max(abs(in.local) - in.inner, vec2<f32>(0.0)));
    return color * clamp(in.reach - distance, 0.0, 1.0);
}

@fragment
fn fs_picture(in: Picture) -> @location(0) vec4<f32> {
    return sampled(in);
}

@fragment
fn fs_picture_in_corners(in: Picture) -> @location(0) vec4<f32> {
    return sampled(in) * kept_at(in.clip.xy);
}
