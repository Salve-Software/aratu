// Each quad is one instance of four vertices; corners, border and antialiasing come from an SDF,
// and a shadow from the integral of a normal distribution over its box, all of it in pixels.
// Only what most boxes need comes before the one branch they take.

const TURN: f32 = 6.2831853 / 65536.0;
const GRADIENT: u32 = 1u;
const SHADOW: u32 = 2u;
// What a box has besides a fill and corners all alike; the bits below are its square corners.
const BORDER: u32 = 16u;
const BLURRED: u32 = 32u;

// Where the circles of the corners have their centers, how far a box reaches from there, below
// zero for one with looks of its own, and the width of its border or the deviation of its blur.
struct Box {
    @builtin(position) clip: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) fill: vec4<f32>,
    @location(2) edge: vec4<f32>,
    @location(3) @interpolate(flat) inner: vec2<f32>,
    @location(4) @interpolate(flat) reach: f32,
    @location(5) @interpolate(flat) extent: f32,
    @location(6) @interpolate(flat) looks: u32,
}

@vertex
fn vs_main(
    @builtin(vertex_index) index: u32,
    @location(0) rect: vec4<f32>,
    @location(1) first: vec4<f32>,
    @location(2) second: vec4<f32>,
    @location(3) shape: vec4<u32>,
) -> Box {
    var out: Box;
    let half_size = rect.zw * 0.5;
    if half_size.x <= 0.0 || half_size.y <= 0.0 {
        out.clip = vec4<f32>(-2.0, -2.0, 0.0, 1.0);
        return out;
    }

    let corner = corner_of(index) * 2.0 - 1.0;
    let end = premultiplied(second);
    var fill = premultiplied(first) * layer.opacity;
    var extent = f32(shape.w) / PARTS / layer.pixel;
    var outset = 1.0;
    var looks = shape.y;
    if shape.z == SHADOW {
        extent = max(extent * 0.5, 0.25);
        outset += 3.0 * extent;
        looks |= BLURRED;
    } else if shape.z == GRADIENT {
        let turn = f32(shape.w) * TURN;
        let way = vec2<f32>(sin(turn), -cos(turn));
        let at = corner * (half_size + layer.pixel);
        let part = 0.5 + 0.5 * dot(at, way) / dot(half_size, abs(way));
        fill = mix(fill, end * layer.opacity, part);
        extent = 0.0;
    } else if extent > 0.0 {
        looks |= BORDER;
    }

    let box = half_size / layer.pixel;
    let round = min(f32(shape.x) / PARTS / layer.pixel, min(box.x, box.y));
    let radius = max(round, 0.5);
    let local = corner * (box + outset);
    let is_bordered = (looks & BORDER) != 0u;
    out.clip = clip_of(rect.xy + half_size + local * layer.pixel);
    out.local = local;
    out.fill = fill;
    out.edge = select(fill, end * layer.opacity + fill * (1.0 - end.a), is_bordered);
    out.inner = box - radius;
    out.reach = select(-radius, radius + 0.5, looks == 0u);
    out.extent = extent;
    out.looks = looks;
    return out;
}

// The part of a normal distribution below each point, in standard deviations.
fn below(x: vec4<f32>) -> vec4<f32> {
    let a = abs(x) * 0.70710678;
    let t = 1.0 + (0.278393 + (0.230389 + (0.000972 + 0.078108 * a) * a) * a) * a;
    let squared = t * t;
    return 0.5 + 0.5 * sign(x) * (1.0 - 1.0 / (squared * squared));
}

// The box blurred, at a point: exact but at its corners, which four rows of it stand for.
fn blurred(half_size: vec2<f32>, radii: vec4<f32>, sigma: f32, at: vec2<f32>) -> f32 {
    let reach = at.y + vec2<f32>(-3.0, 3.0) * sigma;
    let ends = clamp(reach, vec2<f32>(-half_size.y), vec2<f32>(half_size.y));
    let y = mix(vec4<f32>(ends.x), vec4<f32>(ends.y), vec4<f32>(0.125, 0.375, 0.625, 0.875));
    let upper = y < vec4<f32>(0.0);
    let left = select(vec4<f32>(radii.z), vec4<f32>(radii.x), upper);
    let right = select(vec4<f32>(radii.w), vec4<f32>(radii.y), upper);
    let past = abs(y) - half_size.y;
    let zero = vec4<f32>(0.0);
    let into_left = max(past + left, zero);
    let into_right = max(past + right, zero);
    let start = half_size.x - left + sqrt(max(left * left - into_left * into_left, zero));
    let end = half_size.x - right + sqrt(max(right * right - into_right * into_right, zero));
    let across = below((at.x + start) / sigma) - below((at.x - end) / sigma);
    let away = (y - at.y) / sigma;
    let weights = exp(-0.5 * away * away);
    let down = below(vec4<f32>(ends - at.y, 0.0, 0.0) / sigma);
    let sum = max(dot(weights, vec4<f32>(1.0)), 1e-30);
    return dot(across, weights) / sum * (down.y - down.x);
}

// How dark a shadow is at a pixel: whole well inside it, and simple away from its corners.
fn shade(in: Box) -> f32 {
    let radius = -in.reach;
    let sigma = in.extent;
    let half_size = in.inner + radius;
    let is_away = abs(in.local) - in.inner < vec2<f32>(-3.0 * sigma);
    if all(is_away) {
        return 1.0;
    }
    if any(is_away) {
        let sides = vec4<f32>(in.local + half_size, in.local - half_size);
        let parts = below(sides / sigma);
        return (parts.x - parts.z) * (parts.y - parts.w);
    }
    let square = (vec4<u32>(in.looks) & vec4<u32>(1u, 2u, 4u, 8u)) != vec4<u32>(0u);
    let radii = select(vec4<f32>(radius), vec4<f32>(0.0), square);
    return blurred(half_size, radii, sigma, in.local);
}

@fragment
fn fs_main(in: Box) -> @location(0) vec4<f32> {
    var past = abs(in.local) - in.inner;
    if in.reach > 0.0 {
        let distance = length(max(past, vec2<f32>(0.0)));
        return in.fill * clamp(in.reach - distance, 0.0, 1.0);
    }
    var radius = -in.reach;
    if in.looks != BORDER {
        if (in.looks & BLURRED) != 0u {
            return in.fill * shade(in);
        }
        if is_square(in.looks, in.local) {
            past += 0.5 - radius;
            radius = 0.5;
        }
    }
    let outside = length(max(past, vec2<f32>(0.0)));
    let distance = outside + min(max(past.x, past.y), 0.0) - radius;
    let inside_border = clamp(0.5 - distance - in.extent, 0.0, 1.0);
    return mix(in.edge, in.fill, inside_border) * clamp(0.5 - distance, 0.0, 1.0);
}
