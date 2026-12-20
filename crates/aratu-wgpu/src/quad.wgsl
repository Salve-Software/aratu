// Each quad is one instance of four vertices; corners, border and antialiasing come from an SDF.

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

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) @interpolate(flat) half_size: vec2<f32>,
    @location(2) @interpolate(flat) fill: vec4<f32>,
    @location(3) @interpolate(flat) border: vec4<f32>,
    @location(4) @interpolate(flat) shape: vec2<f32>,
}

@vertex
fn vs_main(
    @builtin(vertex_index) index: u32,
    @location(0) rect: vec4<f32>,
    @location(1) fill: vec4<f32>,
    @location(2) border: vec4<f32>,
    @location(3) shape: vec2<f32>,
) -> VertexOutput {
    var out: VertexOutput;
    let size = rect.zw;
    if size.x <= 0.0 || size.y <= 0.0 {
        out.clip = vec4<f32>(-2.0, -2.0, 0.0, 1.0);
        return out;
    }

    let corner = vec2<f32>(f32(index & 1u), f32((index >> 1u) & 1u));
    let half_size = size * 0.5;
    let local = (corner * 2.0 - 1.0) * (half_size + layer.pixel);
    let position = transformed(rect.xy + half_size + local + layer.offset);

    out.clip = vec4<f32>(position * layer.scale + vec2<f32>(-1.0, 1.0), 0.0, 1.0);
    out.local = local;
    out.half_size = half_size;
    out.fill = vec4<f32>(fill.rgb * fill.a, fill.a);
    out.border = vec4<f32>(border.rgb * border.a, border.a);
    out.shape = vec2<f32>(min(shape.x, min(half_size.x, half_size.y)), shape.y);
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let radius = in.shape.x;
    let border_width = in.shape.y;

    let q = abs(in.local) - in.half_size + vec2<f32>(radius);
    let distance = length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - radius;

    let per_pixel = 1.0 / layer.pixel;
    let coverage = clamp(0.5 - distance * per_pixel, 0.0, 1.0);

    var color = in.fill;
    if border_width > 0.0 {
        let inside_border = clamp(0.5 - (distance + border_width) * per_pixel, 0.0, 1.0);
        let edge = in.border + in.fill * (1.0 - in.border.a);
        color = mix(edge, in.fill, inside_border);
    }
    return color * coverage * layer.opacity;
}
