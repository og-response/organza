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
    metal::float2 p_1 = {};
    float t = f_5.moment.x * 0.32;
    metal::float2 _e5 = middle(f_5);
    p_1 = _e5;
    metal::float2 _e7 = p_1;
    metal::float2 _e8 = pointer(f_5);
    metal::float2 apart = _e7 - _e8;
    metal::float2 _e10 = p_1;
    p_1 = _e10 + (((apart * metal::exp(-(metal::dot(apart, apart)) * 9.0)) * 0.55) * f_5.moment.w);
    metal::float2 _e23 = p_1;
    float _e31 = noise((_e23 * 1.35) + metal::float2(t * 0.5, 3.0));
    metal::float2 _e32 = p_1;
    float _e41 = noise((_e32 * 1.35) + metal::float2(7.0, -(t) * 0.45));
    metal::float2 slow = metal::float2(_e31, _e41);
    metal::float2 _e43 = p_1;
    metal::float2 q_2 = _e43 + ((slow * 0.75) * f_5.params.y);
    float _e58 = noise((q_2 * 2.1) + metal::float2(-(t) * 0.6, 11.0));
    float _e66 = noise((q_2 * 2.1) + metal::float2(5.0, t * 0.7));
    metal::float2 fine = metal::float2(_e58, _e66);
    metal::float2 r = q_2 + ((fine * 0.26) * f_5.params.y);
    float sharp = 4.6 * metal::max(f_5.params.w, 0.05);
    metal::float2 a = r - metal::float2(0.46 * metal::cos(t * 0.9), 0.34 * metal::sin(t * 1.1));
    metal::float2 b = r - metal::float2(0.5 * metal::cos((t * 0.7) + 2.2), 0.36 * metal::sin((t * 0.8) + 1.4));
    metal::float2 c = r - metal::float2(0.48 * metal::cos((t * 0.8) + 4.1), 0.38 * metal::sin((t * 1.0) + 3.6));
    metal::float2 d = r - metal::float2(0.4 * metal::sin((t * 0.6) + 0.6), 0.42 * metal::cos((t * 0.9) + 5.2));
    metal::float4 w_1 = metal::exp((-(sharp) * metal::float4(metal::dot(a, a), metal::dot(b, b), metal::dot(c, c), metal::dot(d, d))) * 1.6);
    float sum = ((w_1.x + w_1.y) + w_1.z) + w_1.w;
    metal::float3 rgb = (((((f_5.color0_.xyz * f_5.color0_.xyz) * w_1.x) + ((f_5.color1_.xyz * f_5.color1_.xyz) * w_1.y)) + ((f_5.color2_.xyz * f_5.color2_.xyz) * w_1.z)) + ((f_5.color3_.xyz * f_5.color3_.xyz) * w_1.w)) / metal::float3(sum);
    float alpha = ((((f_5.color0_.w * w_1.x) + (f_5.color1_.w * w_1.y)) + (f_5.color2_.w * w_1.z)) + (f_5.color3_.w * w_1.w)) / sum;
    float _e219 = noise(((r * 1.6) + metal::float2(21.0)) + metal::float2(t * 0.3));
    float thick = 0.5 + (0.5 * _e219);
    return metal::float4(metal::sqrt(rgb) * (0.84 + (0.26 * thick)), alpha);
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
    metal::float3 rgb_1 = metal::saturate((_e4.xyz + metal::float3(grain)) + metal::float3((_e8.x - 0.5) / 255.0));
    float alpha_1 = metal::saturate(_e4.w) * covered;
    return fillOutput { metal::float4(rgb_1 * alpha_1, alpha_1) };
}
