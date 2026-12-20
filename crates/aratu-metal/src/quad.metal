// Each quad is one instance of four vertices; corners, border and antialiasing come from an SDF.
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

struct Style {
    uchar4 fill;
    uchar4 border;
    float radius;
    float border_width;
};

struct VertexOut {
    float4 position [[position]];
    float2 local;
    float2 half_size [[flat]];
    float4 fill [[flat]];
    float4 border [[flat]];
    float2 shape [[flat]];
    float per_pixel [[flat]];
    float opacity [[flat]];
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
    float2 size = rect.zw;
    if (size.x <= 0.0 || size.y <= 0.0) {
        out.position = float4(-2.0, -2.0, 0.0, 1.0);
        return out;
    }

    Style style = styles[instance_id];
    float2 corner = float2(float(vertex_id & 1u), float((vertex_id >> 1u) & 1u));
    float2 half_size = size * 0.5;
    float2 local = (corner * 2.0 - 1.0) * (half_size + layer.pixel);
    float2 position = transformed(layer, rect.xy + half_size + local + layer.offset);
    float4 fill = float4(style.fill) / 255.0;
    float4 border = float4(style.border) / 255.0;

    out.position = float4(position * layer.scale + float2(-1.0, 1.0), 0.0, 1.0);
    out.local = local;
    out.half_size = half_size;
    out.fill = float4(fill.rgb * fill.a, fill.a);
    out.border = float4(border.rgb * border.a, border.a);
    out.shape = float2(min(style.radius, min(half_size.x, half_size.y)), style.border_width);
    out.per_pixel = 1.0 / layer.pixel;
    out.opacity = layer.opacity;
    return out;
}

fragment float4 fs_main(VertexOut in [[stage_in]]) {
    float radius = in.shape.x;
    float border_width = in.shape.y;

    float2 q = abs(in.local) - in.half_size + radius;
    float distance = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - radius;
    float coverage = saturate(0.5 - distance * in.per_pixel);

    float4 color = in.fill;
    if (border_width > 0.0) {
        float inside_border = saturate(0.5 - (distance + border_width) * in.per_pixel);
        float4 edge = in.border + in.fill * (1.0 - in.border.a);
        color = mix(edge, in.fill, inside_border);
    }
    return color * coverage * in.opacity;
}

struct Glyph {
    ushort4 atlas;
    uchar4 color;
    uint page;
};

struct GlyphOut {
    float4 position [[position]];
    float2 texel;
    float4 color [[flat]];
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
    float4 color = float4(glyph.color) / 255.0;

    out.position = float4(position * layer.scale + float2(-1.0, 1.0), 0.0, 1.0);
    out.texel = float2(glyph.atlas.xy) + corner * float2(glyph.atlas.zw);
    out.color = float4(color.rgb * color.a, color.a) * layer.opacity;
    return out;
}

fragment float4 glyph_fs(GlyphOut in [[stage_in]], texture2d<float> atlas [[texture(0)]]) {
    constexpr sampler linear_sampler(filter::linear, address::clamp_to_edge);
    float2 uv = in.texel / float2(atlas.get_width(), atlas.get_height());
    return in.color * atlas.sample(linear_sampler, uv).r;
}

struct Picture {
    ushort4 source;
    uint image;
    float radius;
};

struct PictureOut {
    float4 position [[position]];
    float2 texel;
    float4 source [[flat]];
    float2 local;
    float2 half_size [[flat]];
    float radius [[flat]];
    float per_pixel [[flat]];
    float opacity [[flat]];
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
    float2 half_size = rect.zw * 0.5;
    float2 position = transformed(layer, rect.xy + corner * rect.zw + layer.offset);

    out.position = float4(position * layer.scale + float2(-1.0, 1.0), 0.0, 1.0);
    out.texel = float2(picture.source.xy) + corner * float2(picture.source.zw);
    out.source = float4(picture.source);
    out.local = (corner * 2.0 - 1.0) * half_size;
    out.half_size = half_size;
    out.radius = min(picture.radius, min(half_size.x, half_size.y));
    out.per_pixel = 1.0 / layer.pixel;
    out.opacity = layer.opacity;
    return out;
}

fragment float4 picture_fs(PictureOut in [[stage_in]], texture2d<float> image [[texture(0)]]) {
    constexpr sampler linear_sampler(filter::linear, address::clamp_to_edge);
    float2 low = in.source.xy + 0.5;
    float2 high = max(low, in.source.xy + in.source.zw - 0.5);
    float2 uv = clamp(in.texel, low, high) / float2(image.get_width(), image.get_height());
    float4 color = image.sample(linear_sampler, uv);
    if (in.radius > 0.0) {
        float2 q = abs(in.local) - in.half_size + in.radius;
        float distance = length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - in.radius;
        color *= saturate(0.5 - distance * in.per_pixel);
    }
    return color * in.opacity;
}
