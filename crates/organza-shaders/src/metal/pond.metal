// language: metal2.0
#include <metal_stdlib>
#include <simd/simd.h>

using metal::uint;

struct Fill {
    metal::float4 pos;
    metal::float2 at;
    char _pad2[8];
    metal::float4 box;
    metal::float4 moment;
    metal::float4 params;
    metal::float4 color0_;
    metal::float4 color1_;
    metal::float4 color2_;
    metal::float4 color3_;
    metal::float4 cut;
    float opacity;
    char _pad11[12];
};
constant float PI = 3.1415927;
constant float TAU = 6.2831855;

metal::int2 naga_f2i32(metal::float2 value) {
    return static_cast<metal::int2>(metal::clamp(value, -2147483600.0, 2147483500.0));
}

uint stirred(
    metal::float2 cell
) {
    uint bits = {};
    metal::uint2 at = static_cast<metal::uint2>(naga_f2i32(cell));
    bits = ((at.x * 2748931179u) + (at.y * 1603150295u)) + 745650255u;
    uint _e13 = bits;
    uint _e14 = bits;
    bits = (_e13 ^ (_e14 >> 15u)) * 3786707837u;
    uint _e20 = bits;
    uint _e21 = bits;
    bits = (_e20 ^ (_e21 >> 13u)) * 2043007651u;
    uint _e27 = bits;
    uint _e28 = bits;
    return _e27 ^ (_e28 >> 16u);
}

float chance(
    metal::float2 cell_1
) {
    uint _e1 = stirred(cell_1);
    return static_cast<float>(_e1 >> 8u) / 16777216.0;
}

metal::float2 chances(
    metal::float2 cell_2
) {
    uint _e1 = stirred(cell_2);
    return metal::float2(static_cast<float>(_e1 & 65535u), static_cast<float>(_e1 >> 16u)) / metal::float2(65536.0);
}

float slope(
    metal::float2 cell_3,
    metal::float2 from_corner
) {
    float _e2 = chance(cell_3);
    float angle = _e2 * TAU;
    return metal::dot(metal::float2(metal::cos(angle), metal::sin(angle)), from_corner);
}

float noise(
    metal::float2 p
) {
    metal::float2 cell_4 = metal::floor(p);
    metal::float2 q = p - cell_4;
    metal::float2 w = ((q * q) * q) * ((q * ((q * 6.0) - metal::float2(15.0))) + metal::float2(10.0));
    float _e15 = slope(cell_4, q);
    float _e24 = slope(cell_4 + metal::float2(1.0, 0.0), q - metal::float2(1.0, 0.0));
    float top = metal::mix(_e15, _e24, w.x);
    float _e35 = slope(cell_4 + metal::float2(0.0, 1.0), q - metal::float2(0.0, 1.0));
    float _e42 = slope(cell_4 + metal::float2(1.0), q - metal::float2(1.0));
    float low = metal::mix(_e35, _e42, w.x);
    return metal::mix(top, low, w.y) * 1.5;
}

metal::float4 blend(
    metal::float4 a,
    metal::float4 b,
    float t
) {
    float w_1 = metal::saturate(t);
    return metal::float4(metal::sqrt(metal::mix(a.xyz * a.xyz, b.xyz * b.xyz, w_1)), metal::mix(a.w, b.w, w_1));
}

metal::float3 lit(
    metal::float3 base,
    metal::float3 light
) {
    return metal::float3(1.0) - ((metal::float3(1.0) - metal::saturate(base)) * metal::exp(-(light)));
}

float coverage(
    Fill f_1,
    metal::float2 right,
    metal::float2 down
) {
    float across_edge = {};
    metal::float2 on_axis = {};
    metal::float2 across = {};
    bool local = {};
    metal::float2 half_ = 0.5 * f_1.box.xy;
    metal::float2 q_1 = (metal::abs(f_1.at - half_) - half_) + metal::float2(f_1.box.z);
    float edge = (metal::length(metal::max(q_1, metal::float2(0.0))) + metal::min(metal::max(q_1.x, q_1.y), 0.0)) - f_1.box.z;
    across_edge = f_1.box.w;
    on_axis = f_1.box.ww;
    if (f_1.box.w <= 0.0) {
        across = (q_1.x > q_1.y) ? metal::float2(1.0, 0.0) : metal::float2(0.0, 1.0);
        if (q_1.x > 0.0) {
            local = q_1.y > 0.0;
        } else {
            local = false;
        }
        bool _e58 = local;
        if (_e58) {
            across = metal::normalize(q_1);
        }
        metal::float2 _e60 = across;
        across = _e60 * metal::select(metal::float2(-1.0), metal::float2(1.0), f_1.at >= half_);
        metal::float2 _e69 = across;
        metal::float2 _e71 = across;
        across_edge = 1.0 / metal::max(metal::length(metal::float2(metal::dot(_e69, right), metal::dot(_e71, down))), 0.000001);
        on_axis = metal::float2(1.0) / metal::max(metal::float2(metal::length(metal::float2(right.x, down.x)), metal::length(metal::float2(right.y, down.y))), metal::float2(0.000001));
    }
    metal::float2 _e103 = on_axis;
    metal::float2 cut = metal::saturate((metal::min(f_1.at - f_1.cut.xy, f_1.cut.zw - f_1.at) * _e103) + metal::float2(0.5));
    float _e109 = across_edge;
    return (metal::saturate(0.5 - (edge * _e109)) * cut.x) * cut.y;
}

float swell(
    metal::float2 p_1,
    float t_1
) {
    float _e15 = noise((p_1 * 1.4) + metal::float2(t_1 * 0.12));
    float one = metal::sin((metal::dot(p_1, metal::float2(4.1, 2.3)) - (t_1 * 1.3)) + (1.6 * _e15));
    float _e36 = noise(((p_1 * 1.1) - metal::float2(t_1 * 0.1)) + metal::float2(5.0));
    float two = metal::sin((metal::dot(p_1, metal::float2(-2.7, 4.9)) - (t_1 * 0.9)) + (1.2 * _e36));
    float ring = metal::sin((metal::length(p_1 - metal::float2(0.35, -0.25)) * 9.0) - (t_1 * 1.7));
    return ((((one * 0.45) + (two * 0.35)) + (ring * 0.2)) * 0.5) + 0.5;
}

metal::float4 paint(
    Fill f_2
) {
    float h = {};
    float step = (22.0 * metal::max(f_2.params.w, 0.2)) * metal::max(f_2.params.x, 0.05);
    metal::float2 start = (0.5 * f_2.box.xy) - metal::float2(0.5 * step);
    metal::float2 cell_5 = metal::rint((f_2.at - start) / metal::float2(step));
    metal::float2 centre = start + (cell_5 * step);
    float size = metal::sqrt(f_2.box.x * f_2.box.y);
    metal::float2 p_2 = (centre - (0.5 * f_2.box.xy)) / metal::float2(size);
    float _e42 = swell(p_2, f_2.moment.x);
    h = metal::pow(_e42, 1.6) * f_2.params.y;
    float near = metal::length(centre - f_2.moment.yz) / 150.0;
    float _e55 = h;
    h = _e55 + ((f_2.moment.w * metal::exp((-(near) * near) * 2.2)) * 0.9);
    float _e67 = h;
    float r = step * (0.055 + (0.29 * metal::saturate(_e67)));
    float _e79 = h;
    metal::float2 lift = metal::float2(0.0, -(step) * 0.14) * metal::saturate(_e79);
    float away = metal::length((f_2.at - centre) - lift);
    float dot = metal::saturate(((r - away) * f_2.box.w) + 0.5);
    metal::float2 from_centre = f_2.at - centre;
    float wide = ((r * r) * 5.0) + 1.0;
    float end = metal::exp(((-0.25 * step) * step) / wide);
    float _e112 = h;
    float glow = (metal::max(metal::exp(-(metal::dot(from_centre, from_centre)) / wide) - end, 0.0) * metal::saturate(_e112)) * 0.42;
    float _e119 = h;
    metal::float4 _e124 = blend(f_2.color1_, f_2.color2_, (_e119 * 1.7) - 0.2);
    float _e126 = h;
    metal::float4 _e131 = blend(_e124, f_2.color3_, (_e126 * 1.7) - 0.85);
    float _e132 = h;
    float shade = 0.3 + (0.7 * metal::saturate(_e132 * 1.4));
    metal::float3 ground = f_2.color0_.xyz * (1.0 + (0.25 * (0.5 - (f_2.at.y / f_2.box.y))));
    metal::float3 _e156 = lit(ground, _e131.xyz * glow);
    metal::float3 color = metal::mix(_e156, metal::mix(ground, _e131.xyz, shade), dot * _e131.w);
    return metal::float4(color, metal::max(f_2.color0_.w, dot * _e131.w));
}

struct fillInput {
    metal::float2 at [[user(loc0), center_perspective]];
    metal::float4 box [[user(loc1), flat]];
    metal::float4 moment [[user(loc2), flat]];
    metal::float4 params [[user(loc3), flat]];
    metal::float4 color0_ [[user(loc4), flat]];
    metal::float4 color1_ [[user(loc5), flat]];
    metal::float4 color2_ [[user(loc6), flat]];
    metal::float4 color3_ [[user(loc7), flat]];
    metal::float4 cut [[user(loc8), flat]];
    float opacity [[user(loc9), flat]];
};
struct fillOutput {
    metal::float4 member [[color(0)]];
};
fragment fillOutput fill(
  fillInput varyings [[stage_in]]
, metal::float4 pos [[position]]
) {
    const Fill told = { pos, varyings.at, {}, varyings.box, varyings.moment, varyings.params, varyings.color0_, varyings.color1_, varyings.color2_, varyings.color3_, varyings.cut, varyings.opacity };
    Fill f = {};
    metal::float2 right_1 = metal::dfdx(told.at);
    metal::float2 down_1 = metal::dfdy(told.at);
    float _e5 = coverage(told, right_1, down_1);
    float covered = _e5 * told.opacity;
    f = told;
    if (told.box.w <= 0.0) {
        f.box.w = 1.0 / metal::sqrt(metal::max(metal::abs((right_1.x * down_1.y) - (right_1.y * down_1.x)), 0.000000001));
    }
    Fill _e28 = f;
    metal::float4 _e29 = paint(_e28);
    metal::float4 _e31 = f.pos;
    metal::float2 _e34 = chances(metal::floor(_e31.xy));
    float bright = metal::dot(_e29.xyz, metal::float3(0.3, 0.59, 0.11));
    float _e48 = f.params.z;
    float grain = (((_e34.x + _e34.y) - 1.0) * _e48) * (0.12 + (bright * (1.0 - bright)));
    metal::float3 rgb = metal::saturate((_e29.xyz + metal::float3(grain)) + metal::float3((_e34.x - 0.5) / 255.0));
    float alpha = metal::saturate(_e29.w) * covered;
    return fillOutput { metal::float4(rgb * alpha, alpha) };
}
