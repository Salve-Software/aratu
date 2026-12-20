// Each picture is one instance of four vertices that samples part of an image, with rounded corners.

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
@group(1) @binding(0) var image: texture_2d<f32>;
@group(1) @binding(1) var image_sampler: sampler;

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) texel: vec2<f32>,
    @location(1) @interpolate(flat) source: vec4<f32>,
    @location(2) local: vec2<f32>,
    @location(3) @interpolate(flat) half_size: vec2<f32>,
    @location(4) @interpolate(flat) radius: f32,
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

    let corner = vec2<f32>(f32(index & 1u), f32((index >> 1u) & 1u));
    let half_size = rect.zw * 0.5;
    let position = transformed(rect.xy + corner * rect.zw + layer.offset);

    out.clip = vec4<f32>(position * layer.scale + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
    out.texel = vec2<f32>(source.xy) + corner * vec2<f32>(source.zw);
    out.source = vec4<f32>(source);
    out.local = (corner * 2.0 - 1.0) * half_size;
    out.half_size = half_size;
    out.radius = min(radius, min(half_size.x, half_size.y));
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let low = in.source.xy + 0.5;
    let high = max(low, in.source.xy + in.source.zw - 0.5);
    let uv = clamp(in.texel, low, high) / vec2<f32>(textureDimensions(image));
    var color = textureSample(image, image_sampler, uv);
    if in.radius > 0.0 {
        let q = abs(in.local) - in.half_size + in.radius;
        let distance = length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - in.radius;
        color = color * clamp(0.5 - distance / layer.pixel, 0.0, 1.0);
    }
    return color * layer.opacity;
}
