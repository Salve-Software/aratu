// language: metal2.2
#include <metal_stdlib>
#include <simd/simd.h>

using metal::uint;

struct _mslBufferSizes {
    uint size3;
    uint size4;
};

struct Layer {
    metal::float2 across;
    metal::float2 down;
    metal::float2 offset;
    metal::float2 translate;
    float pixel;
    float opacity;
    metal::float2 stretch;
    metal::float4 arcs_x;
    metal::float4 arcs_y;
    metal::float4 radii;
    metal::float2 even;
    char _pad11[8];
};
typedef metal::float4 type_5[1];
typedef metal::uint4 type_8[1];
struct Plain {
    metal::float4 clip;
    metal::float2 local;
    uint fill;
    char _pad3[4];
    metal::float2 inner;
    float reach;
    char _pad5[4];
};
struct Box {
    metal::float4 clip;
    metal::float2 local;
    uint fill;
    uint edge;
    metal::float2 half_size;
    metal::float2 way;
    metal::uint2 radii;
    float extent;
    uint kind;
};
struct Picture {
    metal::float4 clip;
    metal::float2 uv;
    metal::float2 local;
    metal::float4 bounds;
    metal::float2 half_size;
    metal::uint2 radii;
    float opacity;
    char _pad7[12];
};
struct Glyph {
    metal::float4 clip;
    metal::float2 uv;
    char _pad2[8];
    metal::float4 color;
};
struct Canvas {
    metal::float4 clip;
    metal::float2 uv;
    char _pad2[8];
};
constant float PARTS = 64.0;
constant uint SQUARE = 2047u;
constant metal::float4 NOWHERE = metal::float4(-2.0, -2.0, 0.0, 1.0);
constant float TURN = 0.0000958738;
constant uint KIND = 3u;
constant uint GRADIENT = 1u;
constant uint SHADOW = 2u;
constant uint INNER_SHADOW = 4u;
constant float REACH = 0.499;
constant float INSIDE = 0.55;
constant uint KEEPS_PROPORTIONS = 1u;
constant uint RAMP = 3u;
constant float RAMP_COLORS = 1016.0;

metal::float4 rect_of(
    uint slot,
    constant Layer& layer,
    device type_5 const& rects,
    constant _mslBufferSizes& _buffer_sizes
) {
    metal::float4 rect_4 = rects[slot];
    bool is_free = metal::all(rect_4.zw <= metal::float2(0.0));
    metal::float2 _e13 = layer.stretch;
    return metal::float4(rect_4.xy, is_free ? metal::float2(0.0) : (rect_4.zw + _e13));
}

metal::float2 evened(
    metal::float2 points,
    constant Layer& layer
) {
    metal::float2 _e3 = layer.even;
    return points * _e3;
}

metal::float2 unevened(
    metal::float2 points_1,
    constant Layer& layer
) {
    metal::float2 _e3 = layer.even;
    return points_1 / _e3;
}

metal::float4 clip_of(
    metal::float2 point,
    constant Layer& layer
) {
    metal::float2 _e3 = layer.offset;
    metal::float2 at_6 = point + _e3;
    metal::float2 _e7 = layer.across;
    metal::float2 _e12 = layer.down;
    metal::float2 _e18 = layer.translate;
    return metal::float4(((_e7 * at_6.x) + (_e12 * at_6.y)) + _e18, 0.0, 1.0);
}

float kept_at(
    metal::float2 pixel,
    constant Layer& layer
) {
    metal::float4 zero = metal::float4(0.0);
    metal::float4 _e6 = layer.arcs_x;
    metal::float4 across = metal::max((metal::float4(pixel.x) - _e6) * metal::float4(-1.0, 1.0, -1.0, 1.0), zero);
    metal::float4 _e19 = layer.arcs_y;
    metal::float4 down = metal::max((metal::float4(pixel.y) - _e19) * metal::float4(-1.0, -1.0, 1.0, 1.0), zero);
    metal::float4 _e31 = layer.radii;
    metal::float4 kept = metal::clamp((_e31 + metal::float4(0.5)) - metal::sqrt((across * across) + (down * down)), zero, zero + metal::float4(1.0));
    return metal::min(metal::min(kept.x, kept.y), metal::min(kept.z, kept.w));
}

metal::float4 premultiplied(
    metal::float4 color
) {
    return metal::float4(color.xyz * color.w, color.w);
}

metal::float2 corner_of(
    uint vertex_7
) {
    return metal::float2(static_cast<float>(vertex_7 & 1u), static_cast<float>((vertex_7 >> 1u) & 1u));
}

metal::uint2 halves(
    uint word
) {
    return metal::uint2(word & 65535u, word >> 16u);
}

metal::float4 radii_in(
    metal::float2 size,
    metal::uint2 words
) {
    metal::uint2 last = metal::uint2((words.x >> 22u) | ((words.y & 4u) << 8u), words.y >> 3u);
    metal::uint4 codes = metal::uint4(words.x, words.x >> 11u, last) & metal::uint4(2047u);
    metal::float4 steps = metal::select(static_cast<metal::float4>(codes), metal::float4(0.0), codes == metal::uint4(2047u));
    metal::float4 radii_4 = steps * (static_cast<float>(1u << ((words.y >> 13u) & 6u)) / 32.0);
    metal::float2 along_1 = metal::float2(metal::max(radii_4.x + radii_4.y, radii_4.z + radii_4.w), metal::max(radii_4.x + radii_4.z, radii_4.y + radii_4.w));
    metal::float2 fit = size / metal::max(along_1, metal::float2(0.000001));
    return radii_4 * metal::min(metal::min(fit.x, fit.y), 1.0);
}

float largest_of(
    metal::float4 radii
) {
    return metal::max(metal::max(radii.x, radii.y), metal::max(radii.z, radii.w));
}

metal::uint2 packed(
    metal::float2 half_size,
    metal::float4 radii_1
) {
    float _e2 = largest_of(radii_1);
    bool is_long = _e2 > (metal::min(half_size.x, half_size.y) + 0.01);
    metal::float4 told_3 = is_long ? -(metal::max(radii_1, metal::float4(0.001))) : radii_1;
    return metal::uint2(as_type<uint>(half2(told_3.xy)), as_type<uint>(half2(told_3.zw)));
}

metal::float4 unpacked(
    metal::uint2 radii_2
) {
    return metal::abs(metal::float4(float2(as_type<half2>(radii_2.x)), float2(as_type<half2>(radii_2.y))));
}

float radius_near(
    metal::uint2 radii_3,
    metal::float2 at
) {
    metal::float2 row_2 = float2(as_type<half2>(((at.y < 0.0) ? radii_3.x : radii_3.y)));
    return (at.x < 0.0) ? row_2.x : row_2.y;
}

float distance_past(
    metal::float2 half_size_1,
    float radius,
    metal::float2 at_1
) {
    metal::float2 past = (metal::abs(at_1) - half_size_1) + metal::float2(radius);
    return (metal::length(metal::max(past, metal::float2(0.0))) + metal::min(metal::max(past.x, past.y), 0.0)) - radius;
}

float distance_past_all(
    metal::float2 half_size_2,
    metal::uint2 told,
    metal::float2 at_2
) {
    metal::float4 _e3 = unpacked(told);
    metal::float4 across_1 = (_e3 - metal::float4(half_size_2.x)) + metal::float4(-(at_2.x), at_2.x, -(at_2.x), at_2.x);
    metal::float4 down_1 = (_e3 - metal::float4(half_size_2.y)) + metal::float4(-(at_2.y), -(at_2.y), at_2.y, at_2.y);
    metal::float4 x_1 = metal::max(across_1, metal::float4(0.0));
    metal::float4 y = metal::max(down_1, metal::float4(0.0));
    float _e42 = largest_of((metal::sqrt((x_1 * x_1) + (y * y)) + metal::min(metal::max(across_1, down_1), metal::float4(0.0))) - _e3);
    return _e42;
}

bool is_clear(
    metal::float4 rect,
    metal::uint4 style
) {
    bool local_4 = {};
    bool local_5 = {};
    if (!((rect.z <= 0.0))) {
        local_4 = rect.w <= 0.0;
    } else {
        local_4 = true;
    }
    bool _e12 = local_4;
    if (!(_e12)) {
        local_5 = ((style.x | style.y) >> 24u) == 0u;
    } else {
        local_5 = true;
    }
    bool _e24 = local_5;
    return _e24;
}

metal::float3 hole_of(
    uint word_1
) {
    metal::uint3 steps_1 = metal::uint3(word_1 & 2047u, (word_1 >> 11u) & 2047u, word_1 >> 22u);
    return (static_cast<metal::float3>(steps_1) - metal::float3(1024.0, 1024.0, 512.0)) / metal::float3(8.0);
}

Box box_of(
    metal::float4 rect_1,
    metal::uint4 style_1,
    constant Layer& layer
) {
    Box out_7 = {};
    float outset = REACH;
    metal::float4 edge = {};
    float spread = 0.0;
    bool local_6 = {};
    metal::float2 _e6 = evened(rect_1.zw * 0.5, layer);
    float _e9 = layer.pixel;
    metal::float2 box_1 = _e6 / metal::float2(_e9);
    uint extent = style_1.w >> 16u;
    metal::float4 _e17 = premultiplied(metal::unpack_unorm4x8_to_float(style_1.x));
    float _e20 = layer.opacity;
    metal::float4 fill = _e17 * _e20;
    metal::float4 _e24 = premultiplied(metal::unpack_unorm4x8_to_float(style_1.y));
    edge = fill;
    float _e36 = layer.pixel;
    out_7.extent = (static_cast<float>(extent) / PARTS) / _e36;
    metal::float4 _e40 = radii_in(rect_1.zw, style_1.zw);
    float _e43 = layer.pixel;
    metal::float4 radii_5 = metal::max(_e40 / metal::float4(_e43), metal::float4(0.5));
    out_7.kind = style_1.w & KIND;
    uint _e54 = out_7.kind;
    if (_e54 == SHADOW) {
        local_6 = style_1.y != 0u;
    } else {
        local_6 = false;
    }
    bool _e63 = local_6;
    if (_e63) {
        metal::float3 _e65 = hole_of(style_1.y);
        float _e68 = layer.pixel;
        metal::float3 hole = _e65 / metal::float3(_e68);
        float _e73 = out_7.extent;
        out_7.extent = metal::max(_e73 * 0.5, 0.25);
        metal::float2 _e80 = evened(hole.xy, layer);
        out_7.way = _e80;
        out_7.kind = INNER_SHADOW;
        spread = hole.z;
    } else {
        uint _e85 = out_7.kind;
        if (_e85 == SHADOW) {
            float _e90 = out_7.extent;
            out_7.extent = metal::max(_e90 * 0.5, 0.25);
            float _e96 = largest_of(radii_5);
            out_7.way = box_1 - metal::float2(_e96);
            float _e99 = outset;
            float _e101 = out_7.extent;
            outset = _e99 + (3.0 * _e101);
        } else {
            uint _e106 = out_7.kind;
            if (_e106 == GRADIENT) {
                float turn = static_cast<float>(extent) * TURN;
                metal::float2 _e116 = unevened(metal::float2(metal::sin(turn), -(metal::cos(turn))), layer);
                float _e119 = layer.opacity;
                edge = _e24 * _e119;
                out_7.way = (_e116 * -0.5) / metal::float2(metal::dot(box_1, metal::abs(_e116)));
                out_7.extent = -1.0;
            } else {
                float _e131 = out_7.extent;
                if (_e131 > 0.0) {
                    float _e136 = layer.opacity;
                    edge = (_e24 * _e136) + (fill * (1.0 - _e24.w));
                }
            }
        }
    }
    out_7.fill = metal::pack_float_to_unorm4x8(fill);
    metal::float4 _e146 = edge;
    float _e148 = spread;
    uint _e151 = out_7.kind;
    out_7.edge = (_e151 == INNER_SHADOW) ? as_type<uint>(_e148) : metal::pack_float_to_unorm4x8(_e146);
    float _e156 = outset;
    out_7.local = box_1 + metal::float2(_e156);
    out_7.half_size = box_1;
    metal::uint2 _e161 = packed(box_1, radii_5);
    out_7.radii = _e161;
    Box _e162 = out_7;
    return _e162;
}

metal::float4 opaque_part(
    metal::float4 rect_2,
    metal::uint4 style_2
) {
    bool local_7 = {};
    uint kind = style_2.w & KIND;
    uint alphas = (((kind & GRADIENT) != 0u) ? (style_2.x & style_2.y) : style_2.x) >> 24u;
    if (!((kind == SHADOW))) {
        local_7 = alphas != 255u;
    } else {
        local_7 = true;
    }
    bool _e24 = local_7;
    if (_e24) {
        return metal::float4(0.0);
    }
    metal::float4 _e29 = radii_in(rect_2.zw, style_2.zw);
    float _e30 = largest_of(_e29);
    metal::float2 ends = (rect_2.w > rect_2.z) ? metal::float2(0.0, _e30) : metal::float2(_e30, 0.0);
    return metal::float4(rect_2.xy + ends, (rect_2.xy + rect_2.zw) - ends);
}

metal::float4 painted(
    Box in_9,
    float distance
) {
    float inside_border = metal::clamp((0.5 - distance) - in_9.extent, 0.0, 1.0);
    float part = metal::clamp(((in_9.extent < 0.0) ? 0.5 : 1.0) + metal::dot(in_9.local, in_9.way), 0.0, 1.0);
    metal::float4 color_1 = metal::mix(metal::unpack_unorm4x8_to_float(in_9.edge), metal::unpack_unorm4x8_to_float(in_9.fill), inside_border * part);
    return color_1 * metal::clamp(0.5 - distance, 0.0, 1.0);
}

metal::float4 below(
    metal::float4 x
) {
    metal::float4 a = metal::abs(x) * 0.70710677;
    metal::float4 t = metal::float4(1.0) + ((metal::float4(0.278393) + ((metal::float4(0.230389) + ((metal::float4(0.000972) + (0.078108 * a)) * a)) * a)) * a);
    metal::float4 squared = t * t;
    return metal::float4(0.5) + ((0.5 * metal::sign(x)) * (metal::float4(1.0) - (metal::float4(1.0) / (squared * squared))));
}

metal::float4 cut_by(
    metal::float4 radius_1,
    metal::float4 depth
) {
    metal::float4 into = metal::max(radius_1 - depth, metal::float4(0.0));
    return radius_1 - metal::sqrt(metal::max((radius_1 * radius_1) - (into * into), metal::float4(0.0)));
}

float blurred(
    metal::float2 half_size_3,
    metal::uint2 told_1,
    metal::float2 at_3,
    float sigma
) {
    metal::float4 left = {};
    metal::float4 right = {};
    metal::float2 reach = metal::float2(at_3.y) + (metal::float2(-3.0, 3.0) * sigma);
    metal::float2 ends_1 = metal::clamp(reach, metal::float2(-(half_size_3.y)), metal::float2(half_size_3.y));
    metal::float4 y_1 = metal::mix(metal::float4(ends_1.x), metal::float4(ends_1.y), metal::float4(0.125, 0.375, 0.625, 0.875));
    metal::bool4 upper = y_1 < metal::float4(0.0);
    metal::float4 _e30 = unpacked(told_1);
    metal::float4 _e38 = cut_by(metal::select(_e30.zzzz, _e30.xxxx, upper), metal::float4(half_size_3.y) - metal::abs(y_1));
    left = _e38;
    metal::float4 _e40 = left;
    right = _e40;
    if (metal::any(_e30 != _e30.xxxx)) {
        metal::float4 _e52 = cut_by(metal::select(_e30.wwww, _e30.yyyy, upper), metal::float4(half_size_3.y) - metal::abs(y_1));
        right = _e52;
        float _e53 = radius_near(told_1, at_3);
        if (_e53 < 0.0) {
            metal::float4 _e56 = left;
            metal::float4 _e64 = cut_by(metal::select(_e30.xxxx, _e30.zzzz, upper), metal::float4(half_size_3.y) + metal::abs(y_1));
            left = metal::max(_e56, _e64);
            metal::float4 _e66 = right;
            metal::float4 _e74 = cut_by(metal::select(_e30.yyyy, _e30.wwww, upper), metal::float4(half_size_3.y) + metal::abs(y_1));
            right = metal::max(_e66, _e74);
        }
    }
    metal::float4 _e79 = left;
    metal::float4 start_1 = (metal::float4(at_3.x + half_size_3.x) - _e79) / metal::float4(sigma);
    metal::float4 _e87 = right;
    metal::float4 end_1 = (metal::float4(at_3.x - half_size_3.x) + _e87) / metal::float4(sigma);
    metal::float4 _e92 = below(start_1);
    metal::float4 _e93 = below(end_1);
    metal::float4 across_2 = _e92 - _e93;
    metal::float4 away = (y_1 - metal::float4(at_3.y)) / metal::float4(sigma);
    metal::float4 weights = metal::exp((-0.5 * away) * away);
    metal::float4 _e112 = below(metal::float4(ends_1 - metal::float2(at_3.y), 0.0, 0.0) / metal::float4(sigma));
    float sum = metal::max(metal::dot(weights, metal::float4(1.0)), 0.000000000000000000000000000001);
    return (metal::dot(across_2, weights) / sum) * (_e112.y - _e112.x);
}

float shade(
    metal::float2 half_size_4,
    metal::float2 corner,
    metal::uint2 told_2,
    metal::float2 at_4,
    float sigma_1
) {
    metal::bool2 is_away = (metal::abs(at_4) - corner) < metal::float2(-3.0 * sigma_1);
    if (metal::all(is_away)) {
        return 1.0;
    }
    if (metal::any(is_away)) {
        metal::float4 sides = metal::float4(at_4 + half_size_4, at_4 - half_size_4);
        metal::float4 _e19 = below(sides / metal::float4(sigma_1));
        return (_e19.x - _e19.z) * (_e19.y - _e19.w);
    }
    float _e27 = blurred(half_size_4, told_2, at_4, sigma_1);
    return _e27;
}

float shade_inside(
    Box in_10
) {
    float spread_1 = as_type<float>(in_10.edge);
    metal::float2 hole_1 = in_10.half_size - metal::float2(spread_1);
    if (metal::any(hole_1 <= metal::float2(0.0))) {
        return 1.0;
    }
    metal::float4 _e12 = unpacked(in_10.radii);
    metal::float4 radii_6 = metal::select(metal::max(_e12 - metal::float4(spread_1), metal::float4(0.0)), _e12, _e12 <= metal::float4(0.5));
    float _e22 = largest_of(radii_6);
    metal::float2 corner_2 = hole_1 - metal::float2(_e22);
    metal::uint2 _e25 = packed(hole_1, radii_6);
    float _e30 = shade(hole_1, corner_2, _e25, in_10.local - in_10.way, in_10.extent);
    return 1.0 - _e30;
}

metal::float4 whole(
    Box in_11
) {
    float distance_1 = 0.0;
    if (in_11.kind == SHADOW) {
        float _e9 = shade(in_11.half_size, in_11.way, in_11.radii, in_11.local, in_11.extent);
        return metal::unpack_unorm4x8_to_float(in_11.fill) * _e9;
    }
    float _e15 = radius_near(in_11.radii, in_11.local);
    if (_e15 < 0.0) {
        float _e23 = distance_past_all(in_11.half_size, in_11.radii, in_11.local);
        distance_1 = _e23;
    } else {
        float _e26 = distance_past(in_11.half_size, _e15, in_11.local);
        distance_1 = _e26;
    }
    if (in_11.kind == INNER_SHADOW) {
        float _e30 = distance_1;
        float inside = metal::clamp(0.5 - _e30, 0.0, 1.0);
        float _e38 = shade_inside(in_11);
        return (metal::unpack_unorm4x8_to_float(in_11.fill) * _e38) * inside;
    }
    float _e41 = distance_1;
    metal::float4 _e42 = painted(in_11, _e41);
    return _e42;
}

metal::float4 source_in(
    metal::float2 box,
    metal::float2 first,
    metal::float2 size_1,
    uint word_2,
    constant Layer& layer,
    metal::texture2d<float, metal::access::sample> sheet
) {
    bool local_8 = {};
    if (!(((word_2 & KEEPS_PROPORTIONS) == 0u))) {
        metal::float2 _e13 = layer.stretch;
        local_8 = metal::all(_e13 == metal::float2(0.0));
    } else {
        local_8 = true;
    }
    bool _e19 = local_8;
    if (_e19) {
        return metal::float4(first, size_1);
    }
    metal::float2 image = static_cast<metal::float2>(metal::uint2(sheet.get_width(), sheet.get_height()));
    metal::float2 part_1 = box / metal::float2(metal::max(box.x / image.x, box.y / image.y));
    metal::float2 corner_3 = first + ((size_1 - part_1) * 0.5);
    return metal::float4(metal::max(metal::min(corner_3, image - part_1), metal::float2(0.0)), part_1);
}

metal::float4 numbers_in(
    uint row,
    uint first_1,
    metal::texture2d<float, metal::access::sample> sheet
) {
    uint x_2 = 1016u + first_1;
    metal::float4 _e7 = sheet.read(metal::uint2(metal::uint2(x_2, row)), 0);
    metal::float4 _e15 = sheet.read(metal::uint2(metal::uint2(x_2 + 1u, row)), 0);
    metal::float4 _e23 = sheet.read(metal::uint2(metal::uint2(x_2 + 2u, row)), 0);
    metal::float4 _e31 = sheet.read(metal::uint2(metal::uint2(x_2 + 3u, row)), 0);
    return metal::float4(as_type<float>(metal::pack_float_to_unorm4x8(_e7)), as_type<float>(metal::pack_float_to_unorm4x8(_e15)), as_type<float>(metal::pack_float_to_unorm4x8(_e23)), as_type<float>(metal::pack_float_to_unorm4x8(_e31)));
}

float along(
    uint row_1,
    metal::float2 size_2,
    metal::float2 at_5,
    metal::texture2d<float, metal::access::sample> sheet
) {
    metal::float2 change = {};
    float length = {};
    metal::float4 _e4 = numbers_in(row_1, 0u, sheet);
    metal::float4 _e6 = numbers_in(row_1, 4u, sheet);
    metal::float2 start_and_kind = _e6.xy;
    metal::float2 scaled = _e4.zw * size_2;
    change = _e4.zw;
    length = metal::dot(_e4.zw, _e4.zw);
    if (start_and_kind.y == 0.0) {
        change = scaled;
        length = metal::abs(scaled.x) + metal::abs(scaled.y);
    } else {
        if (start_and_kind.y == 1.0) {
            change = scaled * size_2;
            length = metal::dot(scaled, scaled);
        }
    }
    float _e29 = length;
    if (_e29 <= 0.0) {
        return 1.0;
    }
    metal::float2 _e36 = change;
    float _e37 = length;
    return start_and_kind.x + metal::dot(at_5 - _e4.xy, _e36 / metal::float2(_e37));
}

Picture ramp_of(
    metal::float4 rect_3,
    metal::uint4 style_3,
    metal::float2 corner_1,
    constant Layer& layer,
    metal::texture2d<float, metal::access::sample> sheet
) {
    Picture out_8 = {};
    uint row_3 = style_3.w >> 16u;
    metal::float2 _e9 = evened(rect_3.zw * 0.5, layer);
    float _e12 = layer.pixel;
    metal::float2 box_2 = _e9 / metal::float2(_e12);
    metal::float2 local_9 = ((corner_1 * 2.0) - metal::float2(1.0)) * (box_2 + metal::float2(0.499));
    float _e26 = layer.pixel;
    metal::float2 _e28 = unevened(local_9 * _e26, layer);
    metal::float2 at_7 = metal::float2(0.5) + (_e28 / rect_3.zw);
    metal::float2 texel = metal::float2(1.0) / static_cast<metal::float2>(metal::uint2(sheet.get_width(), sheet.get_height()));
    float y_2 = (static_cast<float>(row_3) + 0.5) * texel.y;
    metal::float4 _e53 = clip_of((rect_3.xy + (rect_3.zw * 0.5)) + _e28, layer);
    out_8.clip = _e53;
    float _e56 = along(row_3, rect_3.zw, at_7, sheet);
    out_8.uv = metal::float2(((_e56 * 1015.0) + 0.5) * texel.x, y_2);
    out_8.local = local_9;
    out_8.bounds = metal::float4(0.5 * texel.x, y_2, 1015.5 * texel.x, y_2);
    out_8.half_size = box_2;
    metal::float4 _e77 = radii_in(rect_3.zw, style_3.zw);
    float _e80 = layer.pixel;
    metal::uint2 _e86 = packed(box_2, metal::max(_e77 / metal::float4(_e80), metal::float4(0.5)));
    out_8.radii = _e86;
    float _e90 = layer.opacity;
    out_8.opacity = _e90;
    Picture _e91 = out_8;
    return _e91;
}

metal::float4 sampled(
    Picture in_12,
    metal::texture2d<float, metal::access::sample> sheet,
    metal::sampler sheet_sampler
) {
    metal::float2 uv = metal::clamp(in_12.uv, in_12.bounds.xy, in_12.bounds.zw);
    metal::float4 _e9 = sheet.sample(sheet_sampler, uv);
    metal::float4 color_2 = _e9 * in_12.opacity;
    float _e14 = radius_near(in_12.radii, in_12.local);
    if (_e14 <= 0.0) {
        if (_e14 == 0.0) {
            return color_2;
        }
        float _e22 = distance_past_all(in_12.half_size, in_12.radii, in_12.local);
        return color_2 * metal::clamp(0.5 - _e22, 0.0, 1.0);
    }
    float _e31 = distance_past(in_12.half_size, _e14, in_12.local);
    return color_2 * metal::clamp(0.5 - _e31, 0.0, 1.0);
}
uint naga_div(uint lhs, uint rhs) {
    return lhs / metal::select(rhs, 1u, rhs == 0u);
}


struct vs_plainInput {
};
struct vs_plainOutput {
    metal::float4 clip [[position]];
    metal::float2 local [[user(loc0), center_no_perspective]];
    uint fill [[user(loc1), flat]];
    metal::float2 inner [[user(loc2), center_no_perspective]];
    float reach [[user(loc3), center_no_perspective]];
};
vertex vs_plainOutput vs_plain(
  uint vertex_ [[vertex_id]]
, constant Layer& layer [[buffer(2)]]
, device type_5 const& rects [[buffer(0)]]
, device type_8 const& styles [[buffer(1)]]
, constant _mslBufferSizes& _buffer_sizes [[buffer(3)]]
) {
    Plain out = {};
    metal::float4 _e3 = rect_of(naga_div(vertex_, 4u), layer, rects, _buffer_sizes);
    metal::uint4 style_4 = styles[naga_div(vertex_, 4u)];
    bool _e10 = is_clear(_e3, style_4);
    if (_e10) {
        out.clip = NOWHERE;
        Plain _e13 = out;
        const auto _tmp = _e13;
        return vs_plainOutput { _tmp.clip, _tmp.local, _tmp.fill, _tmp.inner, _tmp.reach };
    }
    metal::float2 half_size_5 = _e3.zw * 0.5;
    metal::float2 _e17 = evened(half_size_5, layer);
    float _e20 = layer.pixel;
    metal::float2 box_3 = _e17 / metal::float2(_e20);
    metal::float4 _e25 = radii_in(_e3.zw, style_4.zw);
    float _e29 = layer.pixel;
    float radius_2 = metal::max(_e25.x / _e29, 0.5);
    metal::float2 _e33 = corner_of(vertex_);
    metal::float2 local_10 = ((_e33 * 2.0) - metal::float2(1.0)) * (box_3 + metal::float2(0.499));
    float _e48 = layer.pixel;
    metal::float2 _e50 = unevened(local_10 * _e48, layer);
    metal::float4 _e52 = clip_of((_e3.xy + half_size_5) + _e50, layer);
    out.clip = _e52;
    out.local = local_10;
    metal::float4 _e57 = premultiplied(metal::unpack_unorm4x8_to_float(style_4.x));
    float _e60 = layer.opacity;
    out.fill = metal::pack_float_to_unorm4x8(_e57 * _e60);
    out.inner = box_3 - metal::float2(radius_2);
    out.reach = radius_2 + 0.5;
    Plain _e69 = out;
    const auto _tmp_1 = _e69;
    return vs_plainOutput { _tmp_1.clip, _tmp_1.local, _tmp_1.fill, _tmp_1.inner, _tmp_1.reach };
}


struct fs_plainInput {
    metal::float2 local_9 [[user(loc0), center_no_perspective]];
    uint fill [[user(loc1), flat]];
    metal::float2 inner [[user(loc2), center_no_perspective]];
    float reach [[user(loc3), center_no_perspective]];
};
struct fs_plainOutput {
    metal::float4 member_1 [[color(0)]];
};
fragment fs_plainOutput fs_plain(
  fs_plainInput varyings_1 [[stage_in]]
, metal::float4 clip [[position]]
) {
    const Plain in = { clip, varyings_1.local_9, varyings_1.fill, {}, varyings_1.inner, varyings_1.reach };
    metal::float2 past_1 = metal::max(metal::abs(in.local) - in.inner, metal::float2(0.0));
    return fs_plainOutput { metal::unpack_unorm4x8_to_float(in.fill) * metal::clamp(in.reach - metal::length(past_1), 0.0, 1.0) };
}


struct vs_boxInput {
};
struct vs_boxOutput {
    metal::float4 clip [[position]];
    metal::float2 local [[user(loc0), center_no_perspective]];
    uint fill [[user(loc1), flat]];
    uint edge [[user(loc2), flat]];
    metal::float2 half_size [[user(loc3), center_no_perspective]];
    metal::float2 way [[user(loc4), center_no_perspective]];
    metal::uint2 radii [[user(loc5), flat]];
    float extent [[user(loc6), center_no_perspective]];
    uint kind [[user(loc7), flat]];
};
vertex vs_boxOutput vs_box(
  uint vertex_1 [[vertex_id]]
, constant Layer& layer [[buffer(2)]]
, device type_5 const& rects [[buffer(0)]]
, device type_8 const& styles [[buffer(1)]]
, constant _mslBufferSizes& _buffer_sizes [[buffer(3)]]
) {
    Box out_1 = {};
    metal::float4 _e3 = rect_of(naga_div(vertex_1, 4u), layer, rects, _buffer_sizes);
    metal::uint4 style_5 = styles[naga_div(vertex_1, 4u)];
    bool _e10 = is_clear(_e3, style_5);
    if (_e10) {
        out_1.clip = NOWHERE;
        Box _e13 = out_1;
        const auto _tmp_2 = _e13;
        return vs_boxOutput { _tmp_2.clip, _tmp_2.local, _tmp_2.fill, _tmp_2.edge, _tmp_2.half_size, _tmp_2.way, _tmp_2.radii, _tmp_2.extent, _tmp_2.kind };
    }
    Box _e14 = box_of(_e3, style_5, layer);
    out_1 = _e14;
    metal::float2 _e16 = out_1.local;
    metal::float2 _e17 = corner_of(vertex_1);
    out_1.local = _e16 * ((_e17 * 2.0) - metal::float2(1.0));
    metal::float2 _e31 = out_1.local;
    float _e34 = layer.pixel;
    metal::float2 _e36 = unevened(_e31 * _e34, layer);
    metal::float4 _e38 = clip_of((_e3.xy + (_e3.zw * 0.5)) + _e36, layer);
    out_1.clip = _e38;
    Box _e39 = out_1;
    const auto _tmp_3 = _e39;
    return vs_boxOutput { _tmp_3.clip, _tmp_3.local, _tmp_3.fill, _tmp_3.edge, _tmp_3.half_size, _tmp_3.way, _tmp_3.radii, _tmp_3.extent, _tmp_3.kind };
}

uint naga_mod(uint lhs, uint rhs) {
    return lhs % metal::select(rhs, 1u, rhs == 0u);
}


struct vs_cutInput {
};
struct vs_cutOutput {
    metal::float4 clip [[position]];
    metal::float2 local [[user(loc0), center_no_perspective]];
    uint fill [[user(loc1), flat]];
    uint edge [[user(loc2), flat]];
    metal::float2 half_size [[user(loc3), center_no_perspective]];
    metal::float2 way [[user(loc4), center_no_perspective]];
    metal::uint2 radii [[user(loc5), flat]];
    float extent [[user(loc6), center_no_perspective]];
    uint kind [[user(loc7), flat]];
};
vertex vs_cutOutput vs_cut(
  uint vertex_2 [[vertex_id]]
, uint ahead [[instance_id]]
, constant Layer& layer [[buffer(2)]]
, device type_5 const& rects [[buffer(0)]]
, device type_8 const& styles [[buffer(1)]]
, constant _mslBufferSizes& _buffer_sizes [[buffer(3)]]
) {
    Box out_2 = {};
    metal::float2 low = {};
    metal::float2 high = {};
    metal::float2 start = {};
    metal::float2 end = {};
    uint slot_1 = naga_div(vertex_2, 16u);
    metal::float4 _e4 = rect_of(slot_1, layer, rects, _buffer_sizes);
    metal::uint4 style_6 = styles[slot_1];
    bool _e9 = is_clear(_e4, style_6);
    if (_e9) {
        out_2.clip = NOWHERE;
        Box _e12 = out_2;
        const auto _tmp_4 = _e12;
        return vs_cutOutput { _tmp_4.clip, _tmp_4.local, _tmp_4.fill, _tmp_4.edge, _tmp_4.half_size, _tmp_4.way, _tmp_4.radii, _tmp_4.extent, _tmp_4.kind };
    }
    Box _e13 = box_of(_e4, style_6, layer);
    out_2 = _e13;
    metal::float2 reach_1 = out_2.local;
    metal::float2 center = _e4.xy + (_e4.zw * 0.5);
    metal::float4 _e22 = rect_of(slot_1 + ahead, layer, rects, _buffer_sizes);
    metal::uint4 _e26 = styles[slot_1 + ahead];
    metal::float4 _e27 = opaque_part(_e22, _e26);
    metal::float2 _e30 = evened(_e27.xy - center, layer);
    float _e33 = layer.pixel;
    low = metal::clamp((_e30 / metal::float2(_e33)) + metal::float2(0.55), -(reach_1), reach_1);
    metal::float2 _e44 = evened(_e27.zw - center, layer);
    float _e47 = layer.pixel;
    high = metal::clamp((_e44 / metal::float2(_e47)) - metal::float2(0.55), -(reach_1), reach_1);
    metal::float2 _e56 = high;
    metal::float2 _e57 = low;
    if (metal::any(_e56 <= _e57)) {
        low = reach_1;
        high = reach_1;
    }
    start = -(reach_1);
    end = reach_1;
    switch(naga_mod(naga_div(vertex_2, 4u), 4u)) {
        case 0u: {
            float _e69 = low.y;
            end.y = _e69;
            break;
        }
        case 1u: {
            float _e72 = high.y;
            start.y = _e72;
            break;
        }
        case 2u: {
            float _e75 = low.y;
            start.y = _e75;
            float _e77 = low.x;
            float _e79 = high.y;
            end = metal::float2(_e77, _e79);
            break;
        }
        default: {
            float _e82 = high.x;
            float _e84 = low.y;
            start = metal::float2(_e82, _e84);
            float _e88 = high.y;
            end.y = _e88;
            break;
        }
    }
    metal::float2 _e90 = start;
    metal::float2 _e91 = end;
    metal::float2 _e92 = corner_of(vertex_2);
    out_2.local = metal::select(_e90, _e91, _e92 > metal::float2(0.5));
    metal::float2 _e99 = out_2.local;
    float _e102 = layer.pixel;
    metal::float2 _e104 = unevened(_e99 * _e102, layer);
    metal::float4 _e106 = clip_of(center + _e104, layer);
    out_2.clip = _e106;
    Box _e107 = out_2;
    const auto _tmp_5 = _e107;
    return vs_cutOutput { _tmp_5.clip, _tmp_5.local, _tmp_5.fill, _tmp_5.edge, _tmp_5.half_size, _tmp_5.way, _tmp_5.radii, _tmp_5.extent, _tmp_5.kind };
}


struct fs_richInput {
    metal::float2 local_9 [[user(loc0), center_no_perspective]];
    uint fill [[user(loc1), flat]];
    uint edge_1 [[user(loc2), flat]];
    metal::float2 half_size_5 [[user(loc3), center_no_perspective]];
    metal::float2 way [[user(loc4), center_no_perspective]];
    metal::uint2 radii_4 [[user(loc5), flat]];
    float extent [[user(loc6), center_no_perspective]];
    uint kind [[user(loc7), flat]];
};
struct fs_richOutput {
    metal::float4 member_4 [[color(0)]];
};
fragment fs_richOutput fs_rich(
  fs_richInput varyings_4 [[stage_in]]
, metal::float4 clip_1 [[position]]
) {
    const Box in_1 = { clip_1, varyings_4.local_9, varyings_4.fill, varyings_4.edge_1, varyings_4.half_size_5, varyings_4.way, varyings_4.radii_4, varyings_4.extent, varyings_4.kind };
    float _e3 = radius_near(in_1.radii, in_1.local);
    float radius_3 = metal::abs(_e3);
    float _e7 = distance_past(in_1.half_size, radius_3, in_1.local);
    metal::float4 _e8 = painted(in_1, _e7);
    return fs_richOutput { _e8 };
}


struct vs_holeInput {
};
struct vs_holeOutput {
    metal::float4 clip [[position]];
    metal::float2 local [[user(loc0), center_no_perspective]];
    uint fill [[user(loc1), flat]];
    uint edge [[user(loc2), flat]];
    metal::float2 half_size [[user(loc3), center_no_perspective]];
    metal::float2 way [[user(loc4), center_no_perspective]];
    metal::uint2 radii [[user(loc5), flat]];
    float extent [[user(loc6), center_no_perspective]];
    uint kind [[user(loc7), flat]];
};
vertex vs_holeOutput vs_hole(
  uint vertex_3 [[vertex_id]]
, constant Layer& layer [[buffer(2)]]
, device type_5 const& rects [[buffer(0)]]
, device type_8 const& styles [[buffer(1)]]
, constant _mslBufferSizes& _buffer_sizes [[buffer(3)]]
) {
    Box out_3 = {};
    bool local = {};
    metal::float4 _e3 = rect_of(naga_div(vertex_3, 4u), layer, rects, _buffer_sizes);
    metal::uint4 _e8 = styles[naga_div(vertex_3, 4u)];
    metal::uint2 round = _e8.zw & metal::uint2(4294967295u, 65532u);
    if (!((_e3.z <= 0.0))) {
        local = _e3.w <= 0.0;
    } else {
        local = true;
    }
    bool _e25 = local;
    if (_e25) {
        out_3.clip = NOWHERE;
        Box _e28 = out_3;
        const auto _tmp_6 = _e28;
        return vs_holeOutput { _tmp_6.clip, _tmp_6.local, _tmp_6.fill, _tmp_6.edge, _tmp_6.half_size, _tmp_6.way, _tmp_6.radii, _tmp_6.extent, _tmp_6.kind };
    }
    Box _e32 = box_of(_e3, metal::uint4(4278190080u, 0u, round), layer);
    out_3 = _e32;
    metal::float2 _e34 = out_3.local;
    metal::float2 _e35 = corner_of(vertex_3);
    out_3.local = _e34 * ((_e35 * 2.0) - metal::float2(1.0));
    metal::float2 _e49 = out_3.local;
    float _e52 = layer.pixel;
    metal::float2 _e54 = unevened(_e49 * _e52, layer);
    metal::float4 _e56 = clip_of((_e3.xy + (_e3.zw * 0.5)) + _e54, layer);
    out_3.clip = _e56;
    Box _e57 = out_3;
    const auto _tmp_7 = _e57;
    return vs_holeOutput { _tmp_7.clip, _tmp_7.local, _tmp_7.fill, _tmp_7.edge, _tmp_7.half_size, _tmp_7.way, _tmp_7.radii, _tmp_7.extent, _tmp_7.kind };
}


struct fs_wholeInput {
    metal::float2 local_9 [[user(loc0), center_no_perspective]];
    uint fill [[user(loc1), flat]];
    uint edge_1 [[user(loc2), flat]];
    metal::float2 half_size_5 [[user(loc3), center_no_perspective]];
    metal::float2 way [[user(loc4), center_no_perspective]];
    metal::uint2 radii_4 [[user(loc5), flat]];
    float extent [[user(loc6), center_no_perspective]];
    uint kind [[user(loc7), flat]];
};
struct fs_wholeOutput {
    metal::float4 member_6 [[color(0)]];
};
fragment fs_wholeOutput fs_whole(
  fs_wholeInput varyings_6 [[stage_in]]
, metal::float4 clip_2 [[position]]
) {
    const Box in_2 = { clip_2, varyings_6.local_9, varyings_6.fill, varyings_6.edge_1, varyings_6.half_size_5, varyings_6.way, varyings_6.radii_4, varyings_6.extent, varyings_6.kind };
    metal::float4 _e1 = whole(in_2);
    return fs_wholeOutput { _e1 };
}


struct fs_box_in_cornersInput {
    metal::float2 local_9 [[user(loc0), center_no_perspective]];
    uint fill [[user(loc1), flat]];
    uint edge_1 [[user(loc2), flat]];
    metal::float2 half_size_5 [[user(loc3), center_no_perspective]];
    metal::float2 way [[user(loc4), center_no_perspective]];
    metal::uint2 radii_4 [[user(loc5), flat]];
    float extent [[user(loc6), center_no_perspective]];
    uint kind [[user(loc7), flat]];
};
struct fs_box_in_cornersOutput {
    metal::float4 member_7 [[color(0)]];
};
fragment fs_box_in_cornersOutput fs_box_in_corners(
  fs_box_in_cornersInput varyings_7 [[stage_in]]
, metal::float4 clip_3 [[position]]
, constant Layer& layer [[buffer(2)]]
) {
    const Box in_3 = { clip_3, varyings_7.local_9, varyings_7.fill, varyings_7.edge_1, varyings_7.half_size_5, varyings_7.way, varyings_7.radii_4, varyings_7.extent, varyings_7.kind };
    metal::float4 _e1 = whole(in_3);
    float _e4 = kept_at(in_3.clip.xy, layer);
    return fs_box_in_cornersOutput { _e1 * _e4 };
}


struct vs_pictureInput {
};
struct vs_pictureOutput {
    metal::float4 clip [[position]];
    metal::float2 uv [[user(loc0), center_no_perspective]];
    metal::float2 local [[user(loc1), center_no_perspective]];
    metal::float4 bounds [[user(loc2), center_no_perspective]];
    metal::float2 half_size [[user(loc3), center_no_perspective]];
    metal::uint2 radii [[user(loc4), flat]];
    float opacity [[user(loc5), center_no_perspective]];
};
vertex vs_pictureOutput vs_picture(
  uint vertex_4 [[vertex_id]]
, constant Layer& layer [[buffer(2)]]
, metal::texture2d<float, metal::access::sample> sheet [[texture(0)]]
, device type_5 const& rects [[buffer(0)]]
, device type_8 const& styles [[buffer(1)]]
, constant _mslBufferSizes& _buffer_sizes [[buffer(3)]]
) {
    Picture out_4 = {};
    bool local_1 = {};
    bool local_2 = {};
    metal::float4 shown = {};
    metal::float4 _e3 = rect_of(naga_div(vertex_4, 4u), layer, rects, _buffer_sizes);
    metal::uint4 style_7 = styles[naga_div(vertex_4, 4u)];
    if (!((_e3.z <= 0.0))) {
        local_1 = _e3.w <= 0.0;
    } else {
        local_1 = true;
    }
    bool _e20 = local_1;
    if (_e20) {
        out_4.clip = NOWHERE;
        Picture _e23 = out_4;
        const auto _tmp_8 = _e23;
        return vs_pictureOutput { _tmp_8.clip, _tmp_8.uv, _tmp_8.local, _tmp_8.bounds, _tmp_8.half_size, _tmp_8.radii, _tmp_8.opacity };
    }
    bool is_box = (style_7.w & KIND) == RAMP;
    if (is_box) {
        local_2 = style_7.x != 0u;
    } else {
        local_2 = false;
    }
    bool _e35 = local_2;
    if (_e35) {
        metal::float2 _e36 = corner_of(vertex_4);
        Picture _e37 = ramp_of(_e3, style_7, _e36, layer, sheet);
        const auto _tmp_9 = _e37;
        return vs_pictureOutput { _tmp_9.clip, _tmp_9.uv, _tmp_9.local, _tmp_9.bounds, _tmp_9.half_size, _tmp_9.radii, _tmp_9.opacity };
    }
    metal::float2 _e38 = corner_of(vertex_4);
    metal::float2 whole_1 = static_cast<metal::float2>(metal::uint2(sheet.get_width(), sheet.get_height()));
    metal::float2 texel_1 = metal::float2(1.0) / whole_1;
    shown = metal::float4(metal::float2(0.0), whole_1);
    if (!(is_box)) {
        metal::uint2 _e51 = halves(style_7.x);
        metal::uint2 _e53 = halves(style_7.y);
        metal::float4 source = static_cast<metal::float4>(metal::uint4(_e51, _e53));
        metal::float4 _e60 = source_in(_e3.zw, source.xy, source.zw, style_7.w, layer, sheet);
        shown = _e60;
    }
    metal::float4 _e61 = shown;
    metal::float2 first_2 = _e61.xy;
    metal::float4 _e63 = shown;
    metal::float2 size_3 = _e63.zw;
    metal::float2 low_1 = first_2 + metal::float2(0.5);
    metal::float2 high_1 = metal::max(low_1, (first_2 + size_3) - metal::float2(0.5));
    metal::float2 _e76 = evened(_e3.zw * 0.5, layer);
    float _e79 = layer.pixel;
    metal::float2 box_4 = _e76 / metal::float2(_e79);
    metal::float4 _e87 = clip_of(_e3.xy + (_e38 * _e3.zw), layer);
    out_4.clip = _e87;
    out_4.uv = (first_2 + (_e38 * size_3)) * texel_1;
    out_4.local = ((_e38 * 2.0) - metal::float2(1.0)) * box_4;
    out_4.bounds = metal::float4(low_1 * texel_1, high_1 * texel_1);
    out_4.half_size = box_4;
    metal::float4 _e107 = radii_in(_e3.zw, style_7.zw);
    float _e110 = layer.pixel;
    metal::uint2 _e113 = packed(box_4, _e107 / metal::float4(_e110));
    out_4.radii = _e113;
    float _e117 = layer.opacity;
    out_4.opacity = _e117;
    Picture _e118 = out_4;
    const auto _tmp_10 = _e118;
    return vs_pictureOutput { _tmp_10.clip, _tmp_10.uv, _tmp_10.local, _tmp_10.bounds, _tmp_10.half_size, _tmp_10.radii, _tmp_10.opacity };
}


struct fs_pictureInput {
    metal::float2 uv [[user(loc0), center_no_perspective]];
    metal::float2 local_9 [[user(loc1), center_no_perspective]];
    metal::float4 bounds [[user(loc2), center_no_perspective]];
    metal::float2 half_size_5 [[user(loc3), center_no_perspective]];
    metal::uint2 radii_4 [[user(loc4), flat]];
    float opacity [[user(loc5), center_no_perspective]];
};
struct fs_pictureOutput {
    metal::float4 member_9 [[color(0)]];
};
fragment fs_pictureOutput fs_picture(
  fs_pictureInput varyings_9 [[stage_in]]
, metal::float4 clip_4 [[position]]
, metal::texture2d<float, metal::access::sample> sheet [[texture(0)]]
) {
    constexpr metal::sampler sheet_sampler(
        metal::s_address::clamp_to_edge,
        metal::t_address::clamp_to_edge,
        metal::r_address::clamp_to_edge,
        metal::mag_filter::linear,
        metal::min_filter::linear,
        metal::coord::normalized
    );
    const Picture in_4 = { clip_4, varyings_9.uv, varyings_9.local_9, varyings_9.bounds, varyings_9.half_size_5, varyings_9.radii_4, varyings_9.opacity };
    metal::float4 _e1 = sampled(in_4, sheet, sheet_sampler);
    return fs_pictureOutput { _e1 };
}


struct fs_picture_in_cornersInput {
    metal::float2 uv [[user(loc0), center_no_perspective]];
    metal::float2 local_9 [[user(loc1), center_no_perspective]];
    metal::float4 bounds [[user(loc2), center_no_perspective]];
    metal::float2 half_size_5 [[user(loc3), center_no_perspective]];
    metal::uint2 radii_4 [[user(loc4), flat]];
    float opacity [[user(loc5), center_no_perspective]];
};
struct fs_picture_in_cornersOutput {
    metal::float4 member_10 [[color(0)]];
};
fragment fs_picture_in_cornersOutput fs_picture_in_corners(
  fs_picture_in_cornersInput varyings_10 [[stage_in]]
, metal::float4 clip_5 [[position]]
, constant Layer& layer [[buffer(2)]]
, metal::texture2d<float, metal::access::sample> sheet [[texture(0)]]
) {
    constexpr metal::sampler sheet_sampler(
        metal::s_address::clamp_to_edge,
        metal::t_address::clamp_to_edge,
        metal::r_address::clamp_to_edge,
        metal::mag_filter::linear,
        metal::min_filter::linear,
        metal::coord::normalized
    );
    const Picture in_5 = { clip_5, varyings_10.uv, varyings_10.local_9, varyings_10.bounds, varyings_10.half_size_5, varyings_10.radii_4, varyings_10.opacity };
    metal::float4 _e1 = sampled(in_5, sheet, sheet_sampler);
    float _e4 = kept_at(in_5.clip.xy, layer);
    return fs_picture_in_cornersOutput { _e1 * _e4 };
}


struct vs_glyphInput {
};
struct vs_glyphOutput {
    metal::float4 clip [[position]];
    metal::float2 uv [[user(loc0), center_no_perspective]];
    metal::float4 color [[user(loc1), center_no_perspective]];
};
vertex vs_glyphOutput vs_glyph(
  uint vertex_5 [[vertex_id]]
, constant Layer& layer [[buffer(2)]]
, metal::texture2d<float, metal::access::sample> sheet [[texture(0)]]
, device type_5 const& rects [[buffer(0)]]
, device type_8 const& styles [[buffer(1)]]
, constant _mslBufferSizes& _buffer_sizes [[buffer(3)]]
) {
    Glyph out_5 = {};
    bool local_3 = {};
    metal::float4 _e3 = rect_of(naga_div(vertex_5, 4u), layer, rects, _buffer_sizes);
    metal::uint4 style_8 = styles[naga_div(vertex_5, 4u)];
    if (!((_e3.z <= 0.0))) {
        local_3 = _e3.w <= 0.0;
    } else {
        local_3 = true;
    }
    bool _e20 = local_3;
    if (_e20) {
        out_5.clip = NOWHERE;
        Glyph _e23 = out_5;
        const auto _tmp_11 = _e23;
        return vs_glyphOutput { _tmp_11.clip, _tmp_11.uv, _tmp_11.color };
    }
    metal::float2 _e24 = corner_of(vertex_5);
    metal::uint2 _e26 = halves(style_8.x);
    metal::uint2 _e29 = halves(style_8.y);
    metal::float2 texel_2 = static_cast<metal::float2>(_e26) + (_e24 * static_cast<metal::float2>(_e29));
    metal::float4 _e38 = clip_of(_e3.xy + (_e24 * _e3.zw), layer);
    out_5.clip = _e38;
    out_5.uv = texel_2 / static_cast<metal::float2>(metal::uint2(sheet.get_width(), sheet.get_height()));
    metal::float4 _e47 = premultiplied(metal::unpack_unorm4x8_to_float(style_8.z));
    float _e50 = layer.opacity;
    out_5.color = _e47 * _e50;
    Glyph _e52 = out_5;
    const auto _tmp_12 = _e52;
    return vs_glyphOutput { _tmp_12.clip, _tmp_12.uv, _tmp_12.color };
}


struct fs_glyphInput {
    metal::float2 uv [[user(loc0), center_no_perspective]];
    metal::float4 color_1 [[user(loc1), center_no_perspective]];
};
struct fs_glyphOutput {
    metal::float4 member_12 [[color(0)]];
};
fragment fs_glyphOutput fs_glyph(
  fs_glyphInput varyings_12 [[stage_in]]
, metal::float4 clip_6 [[position]]
, metal::texture2d<float, metal::access::sample> sheet [[texture(0)]]
) {
    constexpr metal::sampler sheet_sampler(
        metal::s_address::clamp_to_edge,
        metal::t_address::clamp_to_edge,
        metal::r_address::clamp_to_edge,
        metal::mag_filter::linear,
        metal::min_filter::linear,
        metal::coord::normalized
    );
    const Glyph in_6 = { clip_6, varyings_12.uv, {}, varyings_12.color_1 };
    metal::float4 _e5 = sheet.sample(sheet_sampler, in_6.uv);
    return fs_glyphOutput { in_6.color * _e5.x };
}


struct fs_glyph_in_cornersInput {
    metal::float2 uv [[user(loc0), center_no_perspective]];
    metal::float4 color_1 [[user(loc1), center_no_perspective]];
};
struct fs_glyph_in_cornersOutput {
    metal::float4 member_13 [[color(0)]];
};
fragment fs_glyph_in_cornersOutput fs_glyph_in_corners(
  fs_glyph_in_cornersInput varyings_13 [[stage_in]]
, metal::float4 clip_7 [[position]]
, constant Layer& layer [[buffer(2)]]
, metal::texture2d<float, metal::access::sample> sheet [[texture(0)]]
) {
    constexpr metal::sampler sheet_sampler(
        metal::s_address::clamp_to_edge,
        metal::t_address::clamp_to_edge,
        metal::r_address::clamp_to_edge,
        metal::mag_filter::linear,
        metal::min_filter::linear,
        metal::coord::normalized
    );
    const Glyph in_7 = { clip_7, varyings_13.uv, {}, varyings_13.color_1 };
    metal::float4 _e5 = sheet.sample(sheet_sampler, in_7.uv);
    float _e10 = kept_at(in_7.clip.xy, layer);
    return fs_glyph_in_cornersOutput { (in_7.color * _e5.x) * _e10 };
}


struct vs_canvasInput {
};
struct vs_canvasOutput {
    metal::float4 clip [[position]];
    metal::float2 uv [[user(loc0), center_no_perspective]];
};
vertex vs_canvasOutput vs_canvas(
  uint vertex_6 [[vertex_id]]
, constant Layer& layer [[buffer(2)]]
, metal::texture2d<float, metal::access::sample> sheet [[texture(0)]]
) {
    Canvas out_6 = {};
    metal::float2 _e1 = corner_of(vertex_6);
    metal::float2 _e4 = layer.stretch;
    metal::float2 at_8 = _e1 * _e4;
    metal::float4 _e8 = clip_of(at_8, layer);
    out_6.clip = _e8;
    float _e12 = layer.pixel;
    out_6.uv = (at_8 / metal::float2(_e12)) / static_cast<metal::float2>(metal::uint2(sheet.get_width(), sheet.get_height()));
    Canvas _e19 = out_6;
    const auto _tmp_13 = _e19;
    return vs_canvasOutput { _tmp_13.clip, _tmp_13.uv };
}


struct fs_canvasInput {
    metal::float2 uv [[user(loc0), center_no_perspective]];
};
struct fs_canvasOutput {
    metal::float4 member_15 [[color(0)]];
};
fragment fs_canvasOutput fs_canvas(
  fs_canvasInput varyings_15 [[stage_in]]
, metal::float4 clip_8 [[position]]
, metal::texture2d<float, metal::access::sample> sheet [[texture(0)]]
) {
    constexpr metal::sampler sheet_sampler(
        metal::s_address::clamp_to_edge,
        metal::t_address::clamp_to_edge,
        metal::r_address::clamp_to_edge,
        metal::mag_filter::linear,
        metal::min_filter::linear,
        metal::coord::normalized
    );
    const Canvas in_8 = { clip_8, varyings_15.uv };
    metal::float4 _e4 = sheet.sample(sheet_sampler, in_8.uv);
    return fs_canvasOutput { _e4 };
}
