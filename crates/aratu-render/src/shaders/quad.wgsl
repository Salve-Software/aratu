// Corners, border and antialiasing come from an SDF, and a shadow from the integral of a normal
// distribution over its box, all of it in pixels. There is a shader for fills alone, another for
// borders, gradients and corners that differ too, and the last draws everything. A box that a later
// one hides in part is drawn without that part. `Looks` says which way each box goes. A layer cut
// along round corners has a shader for boxes of every kind.

const TURN: f32 = 6.2831853 / 65536.0;
const GRADIENT: u32 = 1u;
const SHADOW: u32 = 2u;
// Set for a shadow, above the bits that say which corners are square.
const BLURRED: u32 = 16u;
// How far from an edge the center of a pixel can be and still be painted.
const REACH: f32 = 0.499;
// How far inside a box the center of a pixel has to be for nothing to show through it.
const INSIDE: f32 = 0.55;

// Whether a box has no size, or paints nothing in either of its colors.
fn is_clear(rect: vec4<f32>, style: vec4<u32>) -> bool {
    return rect.z <= 0.0 || rect.w <= 0.0 || ((style.x | style.y) >> 24u) == 0u;
}

// The circles of the corners have their centers at `inner`, and the paint ends at `reach` of them.
struct Plain {
    @builtin(position) clip: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) @interpolate(flat) fill: u32,
    @location(2) @interpolate(flat) inner: vec2<f32>,
    @location(3) @interpolate(flat) reach: f32,
}

@vertex
fn vs_plain(@builtin(vertex_index) vertex: u32) -> Plain {
    let rect = rect_of(vertex / 4u);
    let style = styles[vertex / 4u];
    var out: Plain;
    if is_clear(rect, style) {
        out.clip = NOWHERE;
        return out;
    }

    let half_size = rect.zw * 0.5;
    let box = half_size / layer.pixel;
    let round = f32(halves(style.z).x) / PARTS / layer.pixel;
    let radius = max(min(round, min(box.x, box.y)), 0.5);
    let local = (corner_of(vertex) * 2.0 - 1.0) * (box + REACH);
    out.clip = clip_of(rect.xy + half_size + local * layer.pixel);
    out.local = local;
    out.fill = pack4x8unorm(premultiplied(unpack4x8unorm(style.x)) * layer.opacity);
    out.inner = box - radius;
    out.reach = radius + 0.5;
    return out;
}

@fragment
fn fs_plain(in: Plain) -> @location(0) vec4<f32> {
    let past = max(abs(in.local) - in.inner, vec2<f32>(0.0));
    return unpack4x8unorm(in.fill) * clamp(in.reach - length(past), 0.0, 1.0);
}

// `extent` is the width of a border or the deviation of a blur. Along a gradient, the part of the
// fill goes from `start` at the center by `way` for each pixel; what is left is of the edge.
struct Box {
    @builtin(position) clip: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) @interpolate(flat) fill: u32,
    @location(2) @interpolate(flat) edge: u32,
    @location(3) @interpolate(flat) inner: vec2<f32>,
    @location(4) @interpolate(flat) way: vec2<f32>,
    @location(5) @interpolate(flat) radius: f32,
    @location(6) @interpolate(flat) extent: f32,
    @location(7) @interpolate(flat) looks: u32,
}

// All of a box but where its vertices are: `local` is how far from its center it paints.
fn box_of(rect: vec4<f32>, style: vec4<u32>) -> Box {
    var out: Box;
    let half_size = rect.zw * 0.5;
    let box = half_size / layer.pixel;
    let shape = vec4<u32>(halves(style.z), halves(style.w));
    let fill = premultiplied(unpack4x8unorm(style.x)) * layer.opacity;
    let end = premultiplied(unpack4x8unorm(style.y));
    var outset = REACH;
    var edge = fill;
    out.extent = f32(shape.w) / PARTS / layer.pixel;
    out.looks = shape.y;
    if shape.z == SHADOW {
        out.extent = max(out.extent * 0.5, 0.25);
        out.looks |= BLURRED;
        outset += 3.0 * out.extent;
    } else if shape.z == GRADIENT {
        let turn = f32(shape.w) * TURN;
        let way = vec2<f32>(sin(turn), -cos(turn));
        edge = end * layer.opacity;
        out.way = way * -0.5 / dot(box, abs(way));
        out.extent = -1.0;
    } else if out.extent > 0.0 {
        edge = end * layer.opacity + fill * (1.0 - end.a);
    }
    out.fill = pack4x8unorm(fill);
    out.edge = pack4x8unorm(edge);

    let round = f32(shape.x) / PARTS / layer.pixel;
    let radius = max(min(round, min(box.x, box.y)), 0.5);
    out.local = box + outset;
    out.inner = box - radius;
    out.radius = radius;
    return out;
}

@vertex
fn vs_box(@builtin(vertex_index) vertex: u32) -> Box {
    let rect = rect_of(vertex / 4u);
    let style = styles[vertex / 4u];
    var out: Box;
    if is_clear(rect, style) {
        out.clip = NOWHERE;
        return out;
    }
    out = box_of(rect, style);
    out.local *= corner_of(vertex) * 2.0 - 1.0;
    out.clip = clip_of(rect.xy + rect.zw * 0.5 + out.local * layer.pixel);
    return out;
}

// The ends of what nothing shows through of a box, without those its round corners are at.
fn opaque_part(rect: vec4<f32>, style: vec4<u32>) -> vec4<f32> {
    let kind = halves(style.w).x;
    let alphas = select(style.x, style.x & style.y, kind == GRADIENT) >> 24u;
    if kind == SHADOW || alphas != 255u {
        return vec4<f32>(0.0);
    }
    let radius = min(f32(halves(style.z).x) / PARTS, min(rect.z, rect.w) * 0.5);
    let ends = select(vec2<f32>(radius, 0.0), vec2<f32>(0.0, radius), rect.w > rect.z);
    return vec4<f32>(rect.xy + ends, rect.xy + rect.zw - ends);
}

// What is above, below, left and right of the part of a box that another hides, some slots ahead.
@vertex
fn vs_cut(@builtin(vertex_index) vertex: u32, @builtin(instance_index) ahead: u32) -> Box {
    let slot = vertex / 16u;
    let rect = rect_of(slot);
    let style = styles[slot];
    var out: Box;
    if is_clear(rect, style) {
        out.clip = NOWHERE;
        return out;
    }
    out = box_of(rect, style);
    let reach = out.local;
    let center = rect.xy + rect.zw * 0.5;
    let hidden = opaque_part(rect_of(slot + ahead), styles[slot + ahead]);
    var low = clamp((hidden.xy - center) / layer.pixel + INSIDE, -reach, reach);
    var high = clamp((hidden.zw - center) / layer.pixel - INSIDE, -reach, reach);
    if any(high <= low) {
        low = reach;
        high = reach;
    }
    var start = -reach;
    var end = reach;
    switch (vertex / 4u) % 4u {
        case 0u: {
            end.y = low.y;
        }
        case 1u: {
            start.y = high.y;
        }
        case 2u: {
            start.y = low.y;
            end = vec2<f32>(low.x, high.y);
        }
        default: {
            start = vec2<f32>(high.x, low.y);
            end.y = high.y;
        }
    }
    out.local = select(start, end, corner_of(vertex) > vec2<f32>(0.5));
    out.clip = clip_of(center + out.local * layer.pixel);
    return out;
}

fn painted(in: Box) -> vec4<f32> {
    let radius = select(in.radius, 0.5, is_square(in.looks, in.local));
    let past = abs(in.local) - in.inner + (radius - in.radius);
    let outside = length(max(past, vec2<f32>(0.0)));
    let distance = outside + min(max(past.x, past.y), 0.0) - radius;
    let inside_border = clamp(0.5 - distance - in.extent, 0.0, 1.0);
    let part = clamp(select(1.0, 0.5, in.extent < 0.0) + dot(in.local, in.way), 0.0, 1.0);
    let color = mix(unpack4x8unorm(in.edge), unpack4x8unorm(in.fill), inside_border * part);
    return color * clamp(0.5 - distance, 0.0, 1.0);
}

@fragment
fn fs_rich(in: Box) -> @location(0) vec4<f32> {
    return painted(in);
}

// The box of a view, for what was painted there to be taken away by as much as it covers.
@vertex
fn vs_hole(@builtin(vertex_index) vertex: u32) -> Box {
    let rect = rect_of(vertex / 4u);
    let round = styles[vertex / 4u].z;
    var out: Box;
    if rect.z <= 0.0 || rect.w <= 0.0 {
        out.clip = NOWHERE;
        return out;
    }
    out = box_of(rect, vec4<u32>(0xff000000u, 0u, round, 0u));
    out.local *= corner_of(vertex) * 2.0 - 1.0;
    out.clip = clip_of(rect.xy + rect.zw * 0.5 + out.local * layer.pixel);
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
    let sigma = in.extent;
    let half_size = in.inner + in.radius;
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
    let radii = select(vec4<f32>(in.radius), vec4<f32>(0.0), square);
    return blurred(half_size, radii, sigma, in.local);
}

fn whole(in: Box) -> vec4<f32> {
    if (in.looks & BLURRED) != 0u {
        return unpack4x8unorm(in.fill) * shade(in);
    }
    return painted(in);
}

@fragment
fn fs_whole(in: Box) -> @location(0) vec4<f32> {
    return whole(in);
}

@fragment
fn fs_box_in_corners(in: Box) -> @location(0) vec4<f32> {
    return whole(in) * kept_at(in.clip.xy);
}
