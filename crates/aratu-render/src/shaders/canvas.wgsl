// What was drawn apart goes where it belongs, pixel by pixel. The offset of the layer is its corner
// there, and the stretch its size. The canvas may be larger.

struct Canvas {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs_canvas(@builtin(vertex_index) vertex: u32) -> Canvas {
    let at = corner_of(vertex) * layer.stretch;
    var out: Canvas;
    out.clip = clip_of(at);
    out.uv = at / layer.pixel / vec2<f32>(textureDimensions(sheet));
    return out;
}

@fragment
fn fs_canvas(in: Canvas) -> @location(0) vec4<f32> {
    return textureSample(sheet, sheet_sampler, in.uv);
}
