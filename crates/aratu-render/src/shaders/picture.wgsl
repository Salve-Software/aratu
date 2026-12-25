// Each picture samples part of an image, with rounded corners. So does a box with a gradient that a
// style has no room for: it is a row of the image, by the number that is in the style. A box with no
// color of its own shows all of an image.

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
// A kind of box. In its row are the colors first, and then the numbers of the line they are along.
const RAMP: u32 = 3u;
const RAMP_COLORS: f32 = 1016.0;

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

fn numbers_in(row: u32, first: u32) -> vec4<f32> {
    let x = u32(RAMP_COLORS) + first;
    return vec4<f32>(
        bitcast<f32>(pack4x8unorm(textureLoad(sheet, vec2<u32>(x, row), 0))),
        bitcast<f32>(pack4x8unorm(textureLoad(sheet, vec2<u32>(x + 1u, row), 0))),
        bitcast<f32>(pack4x8unorm(textureLoad(sheet, vec2<u32>(x + 2u, row), 0))),
        bitcast<f32>(pack4x8unorm(textureLoad(sheet, vec2<u32>(x + 3u, row), 0))),
    );
}

// How far along the gradient of a row a point is, in parts of a box of this size. The line goes
// through the point `line.xy` in the way `line.zw`: from corner to corner, at right angles in the
// box, or at right angles before it is stretched.
fn along(row: u32, size: vec2<f32>, at: vec2<f32>) -> f32 {
    let line = numbers_in(row, 0u);
    let start_and_kind = numbers_in(row, 4u).xy;
    let scaled = line.zw * size;
    var change = line.zw;
    var length = dot(line.zw, line.zw);
    if start_and_kind.y == 0.0 {
        change = scaled;
        length = abs(scaled.x) + abs(scaled.y);
    } else if start_and_kind.y == 1.0 {
        change = scaled * size;
        length = dot(scaled, scaled);
    }
    if length <= 0.0 {
        return 1.0;
    }
    return start_and_kind.x + dot(at - line.xy, change / length);
}

// Its edges are those of a box, which go a little past it.
fn ramp_of(rect: vec4<f32>, style: vec4<u32>, corner: vec2<f32>) -> Picture {
    let row = style.w >> 16u;
    let box = evened(rect.zw * 0.5) / layer.pixel;
    let local = (corner * 2.0 - 1.0) * (box + REACH);
    let from_middle = unevened(local * layer.pixel);
    let at = 0.5 + from_middle / rect.zw;
    let texel = 1.0 / vec2<f32>(textureDimensions(sheet));
    let y = (f32(row) + 0.5) * texel.y;
    var out: Picture;
    out.clip = clip_of(rect.xy + rect.zw * 0.5 + from_middle);
    out.uv = vec2<f32>((along(row, rect.zw, at) * (RAMP_COLORS - 1.0) + 0.5) * texel.x, y);
    out.local = local;
    out.bounds = vec4<f32>(0.5 * texel.x, y, (RAMP_COLORS - 0.5) * texel.x, y);
    out.half_size = box;
    out.radii = packed(box, max(radii_in(rect.zw, style.zw) / layer.pixel, vec4<f32>(0.5)));
    out.opacity = layer.opacity;
    return out;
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
    let is_box = (style.w & KIND) == RAMP;
    if is_box && style.x != 0u {
        return ramp_of(rect, style, corner_of(vertex));
    }

    let corner = corner_of(vertex);
    let whole = vec2<f32>(textureDimensions(sheet));
    let texel = 1.0 / whole;
    var shown = vec4<f32>(vec2<f32>(0.0), whole);
    if !is_box {
        let source = vec4<f32>(vec4<u32>(halves(style.x), halves(style.y)));
        shown = source_in(rect.zw, source.xy, source.zw, style.w);
    }
    let first = shown.xy;
    let size = shown.zw;
    let low = first + 0.5;
    let high = max(low, first + size - 0.5);
    let box = evened(rect.zw * 0.5) / layer.pixel;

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
