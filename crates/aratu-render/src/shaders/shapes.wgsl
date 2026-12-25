// What the shaders of quads, pictures and glyphs share. All the files make one module, in the order
// layer, shapes, quad, picture, glyph and canvas.
// Each of them draws a slot as four vertices, numbered after it: the first of slot 3 is 12.

// Parts of a point that a border and a blur are kept in.
const PARTS: f32 = 64.0;
// The bits of a radius that say that its corner is square.
const SQUARE: u32 = 2047u;
// Where the vertices of a slot that draws nothing go.
const NOWHERE: vec4<f32> = vec4<f32>(-2.0, -2.0, 0.0, 1.0);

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

// The radii of a box at the top left, top right, bottom left and bottom right, in points, from the
// last two words of its style. Where two do not fit on a side all of them are smaller, as in CSS.
fn radii_in(size: vec2<f32>, words: vec2<u32>) -> vec4<f32> {
    let last = vec2<u32>((words.x >> 22u) | ((words.y & 4u) << 8u), words.y >> 3u);
    let codes = vec4<u32>(words.x, words.x >> 11u, last) & vec4<u32>(SQUARE);
    let steps = select(vec4<f32>(codes), vec4<f32>(0.0), codes == vec4<u32>(SQUARE));
    let radii = steps * (f32(1u << ((words.y >> 13u) & 6u)) / 32.0);
    let along = vec2<f32>(
        max(radii.x + radii.y, radii.z + radii.w),
        max(radii.x + radii.z, radii.y + radii.w),
    );
    let fit = size / max(along, vec2<f32>(1e-6));
    return radii * min(min(fit.x, fit.y), 1.0);
}

fn largest_of(radii: vec4<f32>) -> f32 {
    return max(max(radii.x, radii.y), max(radii.z, radii.w));
}

// The radii as each pixel gets them, in pixels. They are less than zero where an arc goes past the
// middle of a side: there the nearest corner is not the only one that may cut a point.
fn packed(half_size: vec2<f32>, radii: vec4<f32>) -> vec2<u32> {
    let is_long = largest_of(radii) > min(half_size.x, half_size.y) + 0.01;
    let told = select(radii, -max(radii, vec4<f32>(0.001)), is_long);
    return vec2<u32>(pack2x16float(told.xy), pack2x16float(told.zw));
}

fn unpacked(radii: vec2<u32>) -> vec4<f32> {
    return abs(vec4<f32>(unpack2x16float(radii.x), unpack2x16float(radii.y)));
}

fn radius_near(radii: vec2<u32>, at: vec2<f32>) -> f32 {
    let row = unpack2x16float(select(radii.y, radii.x, at.y < 0.0));
    return select(row.y, row.x, at.x < 0.0);
}

// How far a point about the center of a box is out of it, or less than zero.
fn distance_past(half_size: vec2<f32>, radius: f32, at: vec2<f32>) -> f32 {
    let past = abs(at) - half_size + radius;
    return length(max(past, vec2<f32>(0.0))) + min(max(past.x, past.y), 0.0) - radius;
}

fn distance_past_all(half_size: vec2<f32>, told: vec2<u32>, at: vec2<f32>) -> f32 {
    let radii = unpacked(told);
    let across = radii - half_size.x + vec4<f32>(-at.x, at.x, -at.x, at.x);
    let down = radii - half_size.y + vec4<f32>(-at.y, -at.y, at.y, at.y);
    let x = max(across, vec4<f32>(0.0));
    let y = max(down, vec4<f32>(0.0));
    return largest_of(sqrt(x * x + y * y) + min(max(across, down), vec4<f32>(0.0)) - radii);
}
