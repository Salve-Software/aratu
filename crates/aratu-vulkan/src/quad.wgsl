// Each quad is one instance of four vertices; corners, border and antialiasing come from an SDF.

struct Layer {
    across: vec2<f32>,
    down: vec2<f32>,
    offset: vec2<f32>,
    translate: vec2<f32>,
    pixel: f32,
    opacity: f32,
}

var<immediate> layer: Layer;

struct VertexOutput {
    @builtin(position) clip: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) @interpolate(flat) inner: vec2<f32>,
    @location(2) @interpolate(flat) shape: vec2<f32>,
    @location(3) @interpolate(flat) fill: vec4<f32>,
    @location(4) @interpolate(flat) edge: vec4<f32>,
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
    if rect.z <= 0.0 || rect.w <= 0.0 {
        out.clip = vec4<f32>(-2.0, -2.0, 0.0, 1.0);
        return out;
    }

    let corner = vec2<f32>(f32(index & 1u), f32(index >> 1u)) * 2.0 - 1.0;
    let half_size = rect.zw * 0.5;
    let local = corner * (half_size + layer.pixel);
    let point = rect.xy + layer.offset + half_size + local;
    let clip = layer.across * point.x + layer.down * point.y + layer.translate;

    let per_pixel = 1.0 / layer.pixel;
    let radius = min(shape.x, min(half_size.x, half_size.y));
    let inside = vec4<f32>(fill.rgb * fill.a, fill.a);
    let bordered = vec4<f32>(border.rgb * border.a, border.a) + inside * (1.0 - border.a);

    out.clip = vec4<f32>(clip, 0.0, 1.0);
    out.local = local * per_pixel;
    out.inner = (half_size - radius) * per_pixel;
    out.shape = vec2<f32>(radius, shape.y) * per_pixel;
    out.fill = inside * layer.opacity;
    out.edge = select(inside, bordered, shape.y > 0.0) * layer.opacity;
    return out;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    let q = abs(in.local) - in.inner;
    let distance = length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - in.shape.x;
    let coverage = clamp(0.5 - distance, 0.0, 1.0);
    let inside_border = clamp(0.5 - distance - in.shape.y, 0.0, 1.0);
    return mix(in.edge, in.fill, inside_border) * coverage;
}
