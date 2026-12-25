// Corners, border and antialiasing come from an SDF, and a shadow from the integral of a normal
// distribution over its box, all of it in pixels. There is a shader for fills alone, another for
// borders, gradients and corners that differ too, and the last draws everything. A box that a later
// one hides in part is drawn without that part. `Looks` says which way each box goes. A layer cut
// along round corners has a shader for boxes of every kind.

const TURN: f32 = 6.2831853 / 65536.0;
// The kinds of a style, in the lowest bits of its last word. A ramp is a gradient too.
const KIND: u32 = 3u;
const GRADIENT: u32 = 1u;
const SHADOW: u32 = 2u;
// What a pixel gets for a shadow whose second word is not zero: that one is inside of its box.
const INNER_SHADOW: u32 = 4u;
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
    let box = evened(half_size) / layer.pixel;
    let radius = max(radii_in(rect.zw, style.zw).x / layer.pixel, 0.5);
    let local = (corner_of(vertex) * 2.0 - 1.0) * (box + REACH);
    out.clip = clip_of(rect.xy + half_size + unevened(local * layer.pixel));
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
// fill goes from `start` at the center by `way` for each pixel; what is left is of the edge. In a
// shadow, `way` is how far its corners are from the center. In one inside of a box it is where the
// middle of the hole is, and `edge` is how much smaller than the box the hole is on each side.
struct Box {
    @builtin(position) clip: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) @interpolate(flat) fill: u32,
    @location(2) @interpolate(flat) edge: u32,
    @location(3) @interpolate(flat) half_size: vec2<f32>,
    @location(4) @interpolate(flat) way: vec2<f32>,
    @location(5) @interpolate(flat) radii: vec2<u32>,
    @location(6) @interpolate(flat) extent: f32,
    @location(7) @interpolate(flat) kind: u32,
}

// The offset of the hole of an inner shadow and its spread, in points.
fn hole_of(word: u32) -> vec3<f32> {
    let steps = vec3<u32>(word & 0x7ffu, (word >> 11u) & 0x7ffu, word >> 22u);
    return (vec3<f32>(steps) - vec3<f32>(1024.0, 1024.0, 512.0)) / 8.0;
}

// All of a box but where its vertices are: `local` is how far from its center it paints.
fn box_of(rect: vec4<f32>, style: vec4<u32>) -> Box {
    var out: Box;
    let box = evened(rect.zw * 0.5) / layer.pixel;
    let extent = style.w >> 16u;
    let fill = premultiplied(unpack4x8unorm(style.x)) * layer.opacity;
    let end = premultiplied(unpack4x8unorm(style.y));
    var outset = REACH;
    var edge = fill;
    var spread = 0.0;
    out.extent = f32(extent) / PARTS / layer.pixel;
    let radii = max(radii_in(rect.zw, style.zw) / layer.pixel, vec4<f32>(0.5));
    out.kind = style.w & KIND;
    if out.kind == SHADOW && style.y != 0u {
        let hole = hole_of(style.y) / layer.pixel;
        out.extent = max(out.extent * 0.5, 0.25);
        out.way = evened(hole.xy);
        out.kind = INNER_SHADOW;
        spread = hole.z;
    } else if out.kind == SHADOW {
        out.extent = max(out.extent * 0.5, 0.25);
        out.way = box - largest_of(radii);
        outset += 3.0 * out.extent;
    } else if out.kind == GRADIENT {
        let turn = f32(extent) * TURN;
        let way = unevened(vec2<f32>(sin(turn), -cos(turn)));
        edge = end * layer.opacity;
        out.way = way * -0.5 / dot(box, abs(way));
        out.extent = -1.0;
    } else if out.extent > 0.0 {
        edge = end * layer.opacity + fill * (1.0 - end.a);
    }
    out.fill = pack4x8unorm(fill);
    out.edge = select(pack4x8unorm(edge), bitcast<u32>(spread), out.kind == INNER_SHADOW);

    out.local = box + outset;
    out.half_size = box;
    out.radii = packed(box, radii);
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
    out.clip = clip_of(rect.xy + rect.zw * 0.5 + unevened(out.local * layer.pixel));
    return out;
}

// The ends of what nothing shows through of a box, without those its round corners are at.
fn opaque_part(rect: vec4<f32>, style: vec4<u32>) -> vec4<f32> {
    let kind = style.w & KIND;
    let alphas = select(style.x, style.x & style.y, (kind & GRADIENT) != 0u) >> 24u;
    if kind == SHADOW || alphas != 255u {
        return vec4<f32>(0.0);
    }
    let radius = largest_of(radii_in(rect.zw, style.zw));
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
    var low = clamp(evened(hidden.xy - center) / layer.pixel + INSIDE, -reach, reach);
    var high = clamp(evened(hidden.zw - center) / layer.pixel - INSIDE, -reach, reach);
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
    out.clip = clip_of(center + unevened(out.local * layer.pixel));
    return out;
}

fn painted(in: Box, distance: f32) -> vec4<f32> {
    let inside_border = clamp(0.5 - distance - in.extent, 0.0, 1.0);
    let part = clamp(select(1.0, 0.5, in.extent < 0.0) + dot(in.local, in.way), 0.0, 1.0);
    let color = mix(unpack4x8unorm(in.edge), unpack4x8unorm(in.fill), inside_border * part);
    return color * clamp(0.5 - distance, 0.0, 1.0);
}

@fragment
fn fs_rich(in: Box) -> @location(0) vec4<f32> {
    let radius = abs(radius_near(in.radii, in.local));
    return painted(in, distance_past(in.half_size, radius, in.local));
}

// The box of a view, for what was painted there to be taken away by as much as it covers.
@vertex
fn vs_hole(@builtin(vertex_index) vertex: u32) -> Box {
    let rect = rect_of(vertex / 4u);
    let round = styles[vertex / 4u].zw & vec2<u32>(0xffffffffu, 0xfffcu);
    var out: Box;
    if rect.z <= 0.0 || rect.w <= 0.0 {
        out.clip = NOWHERE;
        return out;
    }
    out = box_of(rect, vec4<u32>(0xff000000u, 0u, round));
    out.local *= corner_of(vertex) * 2.0 - 1.0;
    out.clip = clip_of(rect.xy + rect.zw * 0.5 + unevened(out.local * layer.pixel));
    return out;
}

// The part of a normal distribution below each point, in standard deviations.
fn below(x: vec4<f32>) -> vec4<f32> {
    let a = abs(x) * 0.70710678;
    let t = 1.0 + (0.278393 + (0.230389 + (0.000972 + 0.078108 * a) * a) * a) * a;
    let squared = t * t;
    return 0.5 + 0.5 * sign(x) * (1.0 - 1.0 / (squared * squared));
}

// How much shorter a box is at some rows, by how far from the side of a corner they are.
fn cut_by(radius: vec4<f32>, depth: vec4<f32>) -> vec4<f32> {
    let into = max(radius - depth, vec4<f32>(0.0));
    return radius - sqrt(max(radius * radius - into * into, vec4<f32>(0.0)));
}

// The box blurred, at a point: exact but at its corners, which four rows of it stand for.
fn blurred(half_size: vec2<f32>, told: vec2<u32>, at: vec2<f32>, sigma: f32) -> f32 {
    let reach = at.y + vec2<f32>(-3.0, 3.0) * sigma;
    let ends = clamp(reach, vec2<f32>(-half_size.y), vec2<f32>(half_size.y));
    let y = mix(vec4<f32>(ends.x), vec4<f32>(ends.y), vec4<f32>(0.125, 0.375, 0.625, 0.875));
    let upper = y < vec4<f32>(0.0);
    let radii = unpacked(told);
    var left = cut_by(select(radii.zzzz, radii.xxxx, upper), half_size.y - abs(y));
    var right = left;
    if any(radii != radii.xxxx) {
        right = cut_by(select(radii.wwww, radii.yyyy, upper), half_size.y - abs(y));
        if radius_near(told, at) < 0.0 {
            left = max(left, cut_by(select(radii.xxxx, radii.zzzz, upper), half_size.y + abs(y)));
            right = max(right, cut_by(select(radii.yyyy, radii.wwww, upper), half_size.y + abs(y)));
        }
    }
    let start = (at.x + half_size.x - left) / sigma;
    let end = (at.x - half_size.x + right) / sigma;
    let across = below(start) - below(end);
    let away = (y - at.y) / sigma;
    let weights = exp(-0.5 * away * away);
    let down = below(vec4<f32>(ends - at.y, 0.0, 0.0) / sigma);
    let sum = max(dot(weights, vec4<f32>(1.0)), 1e-30);
    return dot(across, weights) / sum * (down.y - down.x);
}

// How dark the shadow of a box is at a point, whose corners are past `corner` from its center: whole
// well inside it, and simple away from its corners.
fn shade(
    half_size: vec2<f32>,
    corner: vec2<f32>,
    told: vec2<u32>,
    at: vec2<f32>,
    sigma: f32,
) -> f32 {
    let is_away = abs(at) - corner < vec2<f32>(-3.0 * sigma);
    if all(is_away) {
        return 1.0;
    }
    if any(is_away) {
        let sides = vec4<f32>(at + half_size, at - half_size);
        let parts = below(sides / sigma);
        return (parts.x - parts.z) * (parts.y - parts.w);
    }
    return blurred(half_size, told, at, sigma);
}

// How dark it is in a box by what is around the hole in it. A square corner stays square.
fn shade_inside(in: Box) -> f32 {
    let spread = bitcast<f32>(in.edge);
    let hole = in.half_size - spread;
    if any(hole <= vec2<f32>(0.0)) {
        return 1.0;
    }
    let own = unpacked(in.radii);
    let radii = select(max(own - spread, vec4<f32>(0.0)), own, own <= vec4<f32>(0.5));
    let corner = hole - largest_of(radii);
    return 1.0 - shade(hole, corner, packed(hole, radii), in.local - in.way, in.extent);
}

fn whole(in: Box) -> vec4<f32> {
    if in.kind == SHADOW {
        let dark = shade(in.half_size, in.way, in.radii, in.local, in.extent);
        return unpack4x8unorm(in.fill) * dark;
    }
    let radius = radius_near(in.radii, in.local);
    var distance = 0.0;
    if radius < 0.0 {
        distance = distance_past_all(in.half_size, in.radii, in.local);
    } else {
        distance = distance_past(in.half_size, radius, in.local);
    }
    if in.kind == INNER_SHADOW {
        let inside = clamp(0.5 - distance, 0.0, 1.0);
        return unpack4x8unorm(in.fill) * shade_inside(in) * inside;
    }
    return painted(in, distance);
}

@fragment
fn fs_whole(in: Box) -> @location(0) vec4<f32> {
    return whole(in);
}

@fragment
fn fs_box_in_corners(in: Box) -> @location(0) vec4<f32> {
    return whole(in) * kept_at(in.clip.xy);
}
