// Each quad is one instance of four vertices; corners, border and antialiasing come from an SDF,
// and a shadow from the integral of a normal distribution over its box. Lengths a pixel's shader
// gets are in pixels, and are interpolated even when constant: `flat` costs more on Apple's GPUs.
#include <metal_stdlib>
using namespace metal;

struct Layer {
    float2 scale;
    float2 offset;
    float pixel;
    float opacity;
    float2 translate;
    float4 matrix;
};

static float2 transformed(constant Layer &layer, float2 point) {
    return layer.matrix.xy * point.x + layer.matrix.zw * point.y + layer.translate;
}

/// Parts of a point that a radius, a border and a blur are kept in.
constant float PARTS = 64.0;
constant float TURN = 2.0 * M_PI_F / 65536.0;
constant ushort GRADIENT = 1;
constant ushort SHADOW = 2;
/// What a box has besides a fill and corners all alike; the bits below are its square corners.
constant ushort BORDER = 16;
constant ushort BLURRED = 32;

/// A color ready to blend.
static float4 premultiplied(uchar4 color) {
    float4 unit = float4(color) / 255.0;
    return float4(unit.rgb * unit.a, unit.a);
}

/// Whether the corner nearest to a point about the center is one of the square ones.
static bool is_square(ushort looks, float2 at) {
    ushort corner = (at.x < 0.0 ? 1 : 2) << (at.y < 0.0 ? 0 : 2);
    return (looks & corner) != 0;
}

/// The part of a normal distribution below each point, in standard deviations.
static half4 below(half4 x) {
    half4 a = abs(x) * M_SQRT1_2_H;
    half4 t = 1.0h + (0.278393h + (0.230389h + (0.000972h + 0.078108h * a) * a) * a) * a;
    half4 squared = t * t;
    return 0.5h + 0.5h * sign(x) * (1.0h - 1.0h / (squared * squared));
}

/// A rounded box blurred, at a point: exact but at its corners, which four rows of it stand for.
static half blurred(float2 half_size, float4 radii, float sigma, float2 at) {
    float2 ends = clamp(at.y + float2(-3.0, 3.0) * sigma, -half_size.y, half_size.y);
    float4 y = mix(float4(ends.x), float4(ends.y), float4(0.125, 0.375, 0.625, 0.875));
    float4 left = select(float4(radii.z), float4(radii.x), y < 0.0);
    float4 right = select(float4(radii.w), float4(radii.y), y < 0.0);
    float4 past = abs(y) - half_size.y;
    float4 into_left = max(past + left, 0.0);
    float4 into_right = max(past + right, 0.0);
    float4 from = half_size.x - left + sqrt(max(left * left - into_left * into_left, 0.0));
    float4 to = half_size.x - right + sqrt(max(right * right - into_right * into_right, 0.0));
    float per_sigma = 1.0 / sigma;
    half4 start = half4(clamp((at.x + from) * per_sigma, -4.0, 4.0));
    half4 end = half4(clamp((at.x - to) * per_sigma, -4.0, 4.0));
    half4 across = below(start) - below(end);
    half4 away = half4((y - at.y) * per_sigma);
    half4 weights = exp(-0.5h * away * away);
    half4 down = below(half4(half2(clamp((ends - at.y) * per_sigma, -4.0, 4.0)), 0.0h, 0.0h));
    half sum = max(dot(weights, half4(1.0h)), 1e-4h);
    return dot(across, weights) / sum * (down.y - down.x);
}

struct Style {
    uchar4 fill;
    uchar4 border;
    ushort radius;
    ushort square;
    ushort kind;
    ushort extent;
};

struct VertexOut {
    float4 position [[position]];
    float2 local [[center_no_perspective]];
    float2 inner [[center_no_perspective]];
    half4 fill [[center_no_perspective]];
    half4 edge [[center_no_perspective]];
    float reach [[center_no_perspective]];
    float extent [[center_no_perspective]];
    ushort looks [[flat]];
};

vertex VertexOut vs_main(
    uint vertex_id [[vertex_id]],
    uint instance_id [[instance_id]],
    const device float4 *rects [[buffer(0)]],
    const device Style *styles [[buffer(1)]],
    constant Layer &layer [[buffer(2)]]
) {
    VertexOut out = {};
    float4 rect = rects[instance_id];
    float2 half_size = rect.zw * 0.5;
    if (half_size.x <= 0.0 || half_size.y <= 0.0) {
        out.position = float4(-2.0, -2.0, 0.0, 1.0);
        return out;
    }

    Style style = styles[instance_id];
    float4 fill = premultiplied(style.fill) * layer.opacity;
    float4 border = premultiplied(style.border);
    float per_pixel = 1.0 / layer.pixel;
    float extent = float(style.extent) / PARTS * per_pixel;
    float2 corner = float2(float(vertex_id & 1u), float((vertex_id >> 1u) & 1u)) * 2.0 - 1.0;
    float outset = 1.0;
    ushort looks = style.square;
    if (style.kind == SHADOW) {
        extent = max(extent * 0.5, 0.25);
        outset += 3.0 * extent;
        looks |= BLURRED;
    } else if (style.kind == GRADIENT) {
        float turn = float(style.extent) * TURN;
        float2 way = float2(sin(turn), -cos(turn));
        float2 at = corner * (half_size + layer.pixel);
        float part = 0.5 + 0.5 * dot(at, way) / dot(half_size, abs(way));
        fill = mix(fill, border * layer.opacity, part);
        extent = 0.0;
    } else if (extent > 0.0) {
        looks |= BORDER;
    }

    float2 box = half_size * per_pixel;
    float radius = min(float(style.radius) / PARTS * per_pixel, min(box.x, box.y));
    radius = max(radius, 0.5);
    float2 local = corner * (box + outset);
    float2 position = transformed(layer, rect.xy + half_size + local * layer.pixel + layer.offset);
    out.position = float4(position * layer.scale + float2(-1.0, 1.0), 0.0, 1.0);
    out.local = local;
    out.inner = box - radius;
    out.fill = half4(fill);
    out.edge = looks & BORDER ? half4(border * layer.opacity + fill * (1.0 - border.a)) : half4(fill);
    out.reach = looks == 0 ? radius + 0.5 : -radius;
    out.extent = extent;
    out.looks = looks;
    return out;
}

/// How dark a shadow is at a pixel.
static half shade(VertexOut in) {
    float radius = -in.reach;
    float sigma = in.extent;
    float2 half_size = in.inner + radius;
    float2 past = abs(in.local) - in.inner;
    if (any(past < -3.0 * sigma)) {
        if (all(past < -3.0 * sigma)) {
            return 1.0h;
        }
        float4 sides = float4(in.local + half_size, in.local - half_size) / sigma;
        half4 parts = below(half4(clamp(sides, -4.0, 4.0)));
        return (parts.x - parts.z) * (parts.y - parts.w);
    }
    float4 radii = select(float4(radius), 0.0, (uint4(in.looks) & uint4(1, 2, 4, 8)) != 0u);
    return blurred(half_size, radii, sigma, in.local);
}

fragment half4 fs_main(VertexOut in [[stage_in]]) {
    float2 past = abs(in.local) - in.inner;
    if (in.reach > 0.0) {
        return in.fill * half(saturate(in.reach - length(max(past, 0.0))));
    }
    float radius = -in.reach;
    ushort looks = in.looks;
    if (looks != BORDER) {
        if (looks & BLURRED) {
            return in.fill * shade(in);
        }
        if (is_square(looks, in.local)) {
            past += 0.5 - radius;
            radius = 0.5;
        }
    }
    float distance = length(max(past, 0.0)) + min(max(past.x, past.y), 0.0) - radius;
    half inside = half(saturate(0.5 - distance - in.extent));
    return mix(in.edge, in.fill, inside) * half(saturate(0.5 - distance));
}

struct Glyph {
    ushort4 atlas;
    uchar4 color;
    uint page;
};

struct GlyphOut {
    float4 position [[position]];
    float2 texel [[center_no_perspective]];
    half4 color [[center_no_perspective]];
};

vertex GlyphOut glyph_vs(
    uint vertex_id [[vertex_id]],
    uint instance_id [[instance_id]],
    const device float4 *rects [[buffer(0)]],
    const device Glyph *glyphs [[buffer(1)]],
    constant Layer &layer [[buffer(2)]]
) {
    GlyphOut out = {};
    float4 rect = rects[instance_id];
    if (rect.z <= 0.0 || rect.w <= 0.0) {
        out.position = float4(-2.0, -2.0, 0.0, 1.0);
        return out;
    }

    Glyph glyph = glyphs[instance_id];
    float2 corner = float2(float(vertex_id & 1u), float((vertex_id >> 1u) & 1u));
    float2 position = transformed(layer, rect.xy + corner * rect.zw + layer.offset);
    out.position = float4(position * layer.scale + float2(-1.0, 1.0), 0.0, 1.0);
    out.texel = float2(glyph.atlas.xy) + corner * float2(glyph.atlas.zw);
    out.color = half4(premultiplied(glyph.color) * layer.opacity);
    return out;
}

/// Between the texels around a point counted in texels, and those of the edge past it.
constexpr sampler texels(coord::pixel, filter::linear, address::clamp_to_edge);

fragment half4 glyph_fs(GlyphOut in [[stage_in]], texture2d<half> atlas [[texture(0)]]) {
    return in.color * atlas.sample(texels, in.texel).r;
}

struct Picture {
    ushort4 source;
    uint image;
    ushort radius;
    ushort square;
};

struct PictureOut {
    float4 position [[position]];
    float2 texel [[center_no_perspective]];
    float4 bounds [[center_no_perspective]];
    float2 local [[center_no_perspective]];
    float2 inner [[center_no_perspective]];
    float reach [[center_no_perspective]];
    half opacity [[center_no_perspective]];
    ushort square [[flat]];
};

vertex PictureOut picture_vs(
    uint vertex_id [[vertex_id]],
    uint instance_id [[instance_id]],
    const device float4 *rects [[buffer(0)]],
    const device Picture *pictures [[buffer(1)]],
    constant Layer &layer [[buffer(2)]]
) {
    PictureOut out = {};
    float4 rect = rects[instance_id];
    if (rect.z <= 0.0 || rect.w <= 0.0) {
        out.position = float4(-2.0, -2.0, 0.0, 1.0);
        return out;
    }

    Picture picture = pictures[instance_id];
    float2 corner = float2(float(vertex_id & 1u), float((vertex_id >> 1u) & 1u));
    float2 position = transformed(layer, rect.xy + corner * rect.zw + layer.offset);
    float4 source = float4(picture.source);
    float2 low = source.xy + 0.5;
    float2 box = rect.zw * 0.5 / layer.pixel;
    float radius = min(float(picture.radius) / PARTS / layer.pixel, min(box.x, box.y));

    out.position = float4(position * layer.scale + float2(-1.0, 1.0), 0.0, 1.0);
    out.texel = source.xy + corner * source.zw;
    out.bounds = float4(low, max(low, source.xy + source.zw - 0.5));
    out.local = (corner * 2.0 - 1.0) * box;
    out.inner = box - radius;
    out.reach = radius > 0.0 ? radius + 0.5 : 0.0;
    out.opacity = half(layer.opacity);
    out.square = picture.square;
    return out;
}

fragment half4 picture_fs(PictureOut in [[stage_in]], texture2d<half> image [[texture(0)]]) {
    half4 color = image.sample(texels, clamp(in.texel, in.bounds.xy, in.bounds.zw)) * in.opacity;
    if (in.reach > 0.0 && !is_square(in.square, in.local)) {
        color *= half(saturate(in.reach - length(max(abs(in.local) - in.inner, 0.0))));
    }
    return color;
}
