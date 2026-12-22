// What the shaders of quads, pictures and glyphs share. A backend puts before them how it tells
// them of the layer they draw, of its columns `rects` and `styles`, and of the texture they sample.
// Each of them draws a slot as four vertices, numbered after it: the first of slot 3 is 12.

// Parts of a point that a radius, a border and a blur are kept in.
const PARTS: f32 = 64.0;

fn premultiplied(color: vec4<f32>) -> vec4<f32> {
    return vec4<f32>(color.rgb * color.a, color.a);
}

// The corner of a quad each of its vertices is at, from 0 to 1.
fn corner_of(vertex: u32) -> vec2<f32> {
    return vec2<f32>(f32(vertex & 1u), f32((vertex >> 1u) & 1u));
}

// The two numbers of sixteen bits a word of a style holds.
fn halves(word: u32) -> vec2<u32> {
    return vec2<u32>(word & 0xffffu, word >> 16u);
}

// Whether the corner nearest to a point about the center is one of the square ones.
fn is_square(looks: u32, at: vec2<f32>) -> bool {
    let corner = select(2u, 1u, at.x < 0.0) << select(2u, 0u, at.y < 0.0);
    return (looks & corner) != 0u;
}
