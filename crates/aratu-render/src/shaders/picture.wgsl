// Each picture is one instance of four vertices that samples part of an image, with rounded corners.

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

@vertex
fn vs_main(
    @builtin(vertex_index) index: u32,
    @location(0) rect: vec4<f32>,
    @location(1) source: vec4<u32>,
    @location(2) round: vec2<u32>,
) -> Picture {
    var out: Picture;
    if rect.z <= 0.0 || rect.w <= 0.0 {
        out.clip = vec4<f32>(-2.0, -2.0, 0.0, 1.0);
        return out;
    }

    let corner = corner_of(index);
    let texel = 1.0 / vec2<f32>(textureDimensions(sheet));
    let first = vec2<f32>(source.xy);
    let size = vec2<f32>(source.zw);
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

@fragment
fn fs_main(in: Picture) -> @location(0) vec4<f32> {
    let uv = clamp(in.uv, in.bounds.xy, in.bounds.zw);
    let color = textureSample(sheet, sheet_sampler, uv) * in.opacity;
    if in.reach == 0.0 || is_square(in.square, in.local) {
        return color;
    }
    let distance = length(max(abs(in.local) - in.inner, vec2<f32>(0.0)));
    return color * clamp(in.reach - distance, 0.0, 1.0);
}
