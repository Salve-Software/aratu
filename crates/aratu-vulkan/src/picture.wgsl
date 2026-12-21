// Each picture is one instance of four vertices that samples part of an image, with rounded corners.

struct Layer {
    across: vec2<f32>,
    down: vec2<f32>,
    offset: vec2<f32>,
    translate: vec2<f32>,
    pixel: f32,
    opacity: f32,
}

var<immediate> layer: Layer;

@group(0) @binding(0) var image: texture_2d<f32>;
@group(0) @binding(1) var image_sampler: sampler;

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) bounds: vec4<f32>,
    @location(2) local: vec2<f32>,
    @location(3) @interpolate(flat) inner: vec2<f32>,
    @location(4) @interpolate(flat) shape: vec2<f32>,
}

@vertex
fn vs_main(
    @builtin(vertex_index) index: u32,
    @location(0) rect: vec4<f32>,
    @location(1) source: vec4<u32>,
    @location(2) radius: f32,
) -> VertexOutput {
    var out: VertexOutput;
    if rect.z <= 0.0 || rect.w <= 0.0 {
        out.clip = vec4<f32>(-2.0, -2.0, 0.0, 1.0);
        return out;
    }

    let corner = vec2<f32>(f32(index & 1u), f32(index >> 1u));
    let point = rect.xy + layer.offset + corner * rect.zw;
    let clip = layer.across * point.x + layer.down * point.y + layer.translate;

    let texel = 1.0 / vec2<f32>(textureDimensions(image));
    let first = vec2<f32>(source.xy);
    let size = vec2<f32>(source.zw);
    let low = first + 0.5;
    let high = max(low, first + size - 0.5);

    let per_pixel = 1.0 / layer.pixel;
    let half_size = rect.zw * 0.5;
    let round = min(radius, min(half_size.x, half_size.y));

    out.clip = vec4<f32>(clip, 0.0, 1.0);
    out.uv = (first + corner * size) * texel;
    out.bounds = vec4<f32>(low * texel, high * texel);
    out.local = (corner * 2.0 - 1.0) * half_size * per_pixel;
    out.inner = (half_size - round) * per_pixel;
    out.shape = vec2<f32>(round * per_pixel, layer.opacity);
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let uv = clamp(in.uv, in.bounds.xy, in.bounds.zw);
    var color = textureSample(image, image_sampler, uv) * in.shape.y;
    if in.shape.x > 0.0 {
        let q = abs(in.local) - in.inner;
        let distance = length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - in.shape.x;
        color = color * clamp(0.5 - distance, 0.0, 1.0);
    }
    return color;
}
