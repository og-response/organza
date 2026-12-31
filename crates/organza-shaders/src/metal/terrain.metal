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

float unit(
    Fill f_1
) {
    return metal::sqrt(metal::max(f_1.box.x * f_1.box.y, 1.0)) * metal::max(f_1.params.x, 0.01);
}

metal::float2 middle(
    Fill f_2
) {
    float _e7 = unit(f_2);
    return (f_2.at - (0.5 * f_2.box.xy)) / metal::float2(_e7);
}

metal::float2 pointer(
    Fill f_3
) {
    float _e8 = unit(f_3);
    return (f_3.moment.yz - (0.5 * f_3.box.xy)) / metal::float2(_e8);
}

metal::float2 turned(
    metal::float2 p,
    float angle
) {
    float s = metal::sin(angle);
    float c = metal::cos(angle);
    return metal::float2((p.x * c) - (p.y * s), (p.x * s) + (p.y * c));
}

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
    float angle_1 = _e2 * TAU;
    return metal::dot(metal::float2(metal::cos(angle_1), metal::sin(angle_1)), from_corner);
}

float noise(
    metal::float2 p_1
) {
    metal::float2 cell_4 = metal::floor(p_1);
    metal::float2 q = p_1 - cell_4;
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
    Fill f_4
) {
    metal::float2 half_ = 0.5 * f_4.box.xy;
    metal::float2 q_1 = (metal::abs(f_4.at - half_) - half_) + metal::float2(f_4.box.z);
    float edge = (metal::length(metal::max(q_1, metal::float2(0.0))) + metal::min(metal::max(q_1.x, q_1.y), 0.0)) - f_4.box.z;
    metal::float2 cut = metal::saturate((metal::min(f_4.at - f_4.cut.xy, f_4.cut.zw - f_4.at) * f_4.box.w) + metal::float2(0.5));
    return (metal::saturate(0.5 - (edge * f_4.box.w)) * cut.x) * cut.y;
}

metal::float4 paint(
    Fill f_5
) {
    float h = {};
    float t_1 = f_5.moment.x * 0.045;
    metal::float2 _e5 = middle(f_5);
    metal::float2 _e6 = pointer(f_5);
    metal::float2 apart = _e5 - _e6;
    metal::float2 q_2 = (_e5 * 1.35) + metal::float2(t_1 * 0.6, -(t_1) * 0.4);
    float _e20 = noise(q_2 + metal::float2(0.0, t_1));
    metal::float2 _e24 = turned(q_2, 0.7);
    float _e34 = noise(((_e24 * 2.1) + metal::float2(9.0)) - metal::float2(t_1 * 0.8));
    metal::float2 _e39 = turned(q_2, 1.9);
    float _e45 = noise((_e39 * 4.3) + metal::float2(31.0));
    h = ((_e20 * 0.62) + (_e34 * 0.26)) + (_e45 * 0.06);
    float _e50 = h;
    h = (_e50 * f_5.params.y) + ((0.42 * f_5.moment.w) * metal::exp(-(metal::dot(apart, apart)) * 11.0));
    float _e65 = h;
    float level = (_e65 * 11.0) * metal::max(f_5.params.w, 0.1);
    float _e73 = metal::fwidth(level);
    float steep = metal::max(_e73, 0.0001);
    float nearest = metal::rint(level);
    float away = (metal::abs(level - nearest) / steep) / f_5.box.w;
    float main_ = 1.0 - metal::step(0.5, metal::abs(nearest - (5.0 * metal::rint(nearest / 5.0))));
    float line = metal::saturate(((metal::mix(0.5, 0.95, main_) - away) * f_5.box.w) + 0.5);
    float room = metal::smoothstep(0.75, 0.25, steep);
    float _e107 = h;
    float height = metal::saturate((_e107 * 0.75) + 0.5);
    metal::float4 _e119 = blend(f_5.color1_, f_5.color2_, (height * 2.0) - 0.35);
    metal::float4 _e125 = blend(_e119, f_5.color3_, (height * 2.0) - 1.05);
    metal::float3 _e138 = lit(f_5.color0_.xyz, (_e125.xyz * _e125.xyz) * (0.03 + (((0.16 * height) * height) * height)));
    float ink = (((line * room) * metal::mix(0.42, 0.95, main_)) * (0.35 + (0.65 * height))) * _e125.w;
    float glow = (((metal::exp(-(away) * 0.55) * main_) * room) * 0.16) * height;
    metal::float3 _e162 = lit(_e138, _e125.xyz * glow);
    return metal::float4(metal::mix(_e162, _e125.xyz, ink), metal::max(f_5.color0_.w, ink));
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
    const Fill f = { pos, varyings.at, {}, varyings.box, varyings.moment, varyings.params, varyings.color0_, varyings.color1_, varyings.color2_, varyings.color3_, varyings.cut, varyings.opacity };
    float _e1 = coverage(f);
    float covered = _e1 * f.opacity;
    metal::float4 _e4 = paint(f);
    metal::float2 _e8 = chances(metal::floor(f.pos.xy));
    float bright = metal::dot(_e4.xyz, metal::float3(0.3, 0.59, 0.11));
    float grain = (((_e8.x + _e8.y) - 1.0) * f.params.z) * (0.12 + (bright * (1.0 - bright)));
    metal::float3 rgb = metal::saturate((_e4.xyz + metal::float3(grain)) + metal::float3((_e8.x - 0.5) / 255.0));
    float alpha = metal::saturate(_e4.w) * covered;
    return fillOutput { metal::float4(rgb * alpha, alpha) };
}
