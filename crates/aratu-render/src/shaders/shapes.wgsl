// What the shaders of quads, pictures and glyphs share. A backend puts before them how it tells
// them of the layer they draw and of the texture they sample.

// Parts of a point that a radius, a border and a blur are kept in.
const PARTS: f32 = 64.0;

fn premultiplied(color: vec4<f32>) -> vec4<f32> {
    return vec4<f32>(color.rgb * color.a, color.a);
}

// The corner of a quad each of its vertices is at, from 0 to 1.
fn corner_of(index: u32) -> vec2<f32> {
    return vec2<f32>(f32(index & 1u), f32((index >> 1u) & 1u));
}

// Whether the corner nearest to a point about the center is one of the square ones.
fn is_square(looks: u32, at: vec2<f32>) -> bool {
    let corner = select(2u, 1u, at.x < 0.0) << select(2u, 0u, at.y < 0.0);
    return (looks & corner) != 0u;
}
