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

float chance(
    metal::float2 cell
) {
    metal::float3 p = {};
    p = metal::fract(cell.xyx * metal::float3(0.1031, 0.103, 0.0973));
    metal::float3 _e9 = p;
    metal::float3 _e10 = p;
    metal::float3 _e11 = p;
    p = _e9 + metal::float3(metal::dot(_e10, _e11.yzx + metal::float3(33.33)));
    float _e20 = p.x;
    float _e22 = p.y;
    float _e25 = p.z;
    return metal::fract((_e20 + _e22) * _e25);
}

metal::float2 chances(
    metal::float2 cell_1
) {
    metal::float3 p_1 = {};
    p_1 = metal::fract(cell_1.xyx * metal::float3(0.1031, 0.103, 0.0973));
    metal::float3 _e9 = p_1;
    metal::float3 _e10 = p_1;
    metal::float3 _e11 = p_1;
    p_1 = _e9 + metal::float3(metal::dot(_e10, _e11.yzx + metal::float3(33.33)));
    metal::float3 _e19 = p_1;
    metal::float3 _e21 = p_1;
    metal::float3 _e24 = p_1;
    return metal::fract((_e19.xx + _e21.yz) * _e24.zy);
}

float slope(
    metal::float2 cell_2,
    metal::float2 from_corner
) {
    float _e2 = chance(cell_2);
    float angle = _e2 * TAU;
    return metal::dot(metal::float2(metal::cos(angle), metal::sin(angle)), from_corner);
}

float noise(
    metal::float2 p_2
) {
    metal::float2 cell_3 = metal::floor(p_2);
    metal::float2 q = p_2 - cell_3;
    metal::float2 w = ((q * q) * q) * ((q * ((q * 6.0) - metal::float2(15.0))) + metal::float2(10.0));
    float _e15 = slope(cell_3, q);
    float _e24 = slope(cell_3 + metal::float2(1.0, 0.0), q - metal::float2(1.0, 0.0));
    float top = metal::mix(_e15, _e24, w.x);
    float _e35 = slope(cell_3 + metal::float2(0.0, 1.0), q - metal::float2(0.0, 1.0));
    float _e42 = slope(cell_3 + metal::float2(1.0), q - metal::float2(1.0));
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
    Fill f_2
) {
    metal::float2 half_ = 0.5 * f_2.box.xy;
    metal::float2 q_1 = (metal::abs(f_2.at - half_) - half_) + metal::float2(f_2.box.z);
    float edge = (metal::length(metal::max(q_1, metal::float2(0.0))) + metal::min(metal::max(q_1.x, q_1.y), 0.0)) - f_2.box.z;
    metal::float2 cut = metal::saturate((metal::min(f_2.at - f_2.cut.xy, f_2.cut.zw - f_2.at) * f_2.box.w) + metal::float2(0.5));
    return (metal::saturate(0.5 - (edge * f_2.box.w)) * cut.x) * cut.y;
}

float dust(
    metal::float2 at,
    float t_1,
    float cell_size,
    float seed
) {
    metal::float2 q_2 = at + metal::float2((metal::sin((t_1 * 0.31) + seed) * 22.0) + (t_1 * 3.0), t_1 * (5.0 + seed));
    metal::float2 cell_4 = metal::floor(q_2 / metal::float2(cell_size));
    metal::float2 _e25 = chances(cell_4 + metal::float2(seed * 17.0));
    metal::float2 apart = q_2 - (((cell_4 + metal::float2(0.2)) + (0.6 * _e25)) * cell_size);
    float life = 0.5 + (0.5 * metal::sin((t_1 * (0.6 + _e25.x)) + (_e25.y * TAU)));
    float _e56 = chance(cell_4 + metal::float2(seed));
    return (metal::smoothstep(1.5 + _e25.y, 0.0, metal::length(apart)) * life) * metal::step(0.45, _e56);
}

metal::float4 paint(
    Fill f_3
) {
    metal::float3 color = {};
    float t_2 = f_3.moment.x;
    float _e3 = unit(f_3);
    float lean = ((f_3.moment.y / f_3.box.x) - 0.5) * f_3.moment.w;
    metal::float2 source = metal::float2(f_3.box.x * ((0.5 + (0.12 * metal::sin(t_2 * 0.11))) + (0.16 * lean)), -0.42 * f_3.box.y);
    metal::float2 ray = f_3.at - source;
    float far = metal::length(ray) / _e3;
    float angle_1 = metal::atan2(ray.x, ray.y) - (lean * 0.25);
    float _e50 = noise(metal::float2((angle_1 * 5.0) + (t_2 * 0.05), t_2 * 0.1));
    float _e61 = noise(metal::float2((angle_1 * 15.0) - (t_2 * 0.09), (t_2 * 0.16) + 5.0));
    float _e72 = noise(metal::float2((angle_1 * 43.0) + (t_2 * 0.12), (t_2 * 0.21) + 11.0));
    float shaft = metal::saturate(((0.34 + (0.52 * _e50)) + (0.3 * _e61)) + (0.12 * _e72));
    float cone = metal::exp((-(angle_1) * angle_1) * 2.6);
    float fade = metal::exp(-(far) * 1.05) * 2.1;
    float light_1 = (((shaft * shaft) * cone) * fade) * f_3.params.y;
    metal::float4 _e107 = blend(f_3.color3_, f_3.color2_, (far * 0.9) - 0.15);
    metal::float4 _e117 = blend(_e107, f_3.color1_, ((far * 0.9) - 0.75) + (metal::abs(angle_1) * 0.5));
    float haze = (metal::exp(-(far) * 1.9) * 0.55) * f_3.params.y;
    metal::float3 _e138 = lit(f_3.color0_.xyz, (_e117.xyz * _e117.xyz) * ((light_1 * 2.1) + (haze * 0.6)));
    color = _e138;
    float _e143 = dust(f_3.at, t_2, 46.0, 1.0);
    float _e149 = dust(f_3.at, t_2 * 0.7, 31.0, 4.0);
    float specks = _e143 + (0.7 * _e149);
    metal::float3 _e153 = color;
    metal::float3 _e165 = lit(_e153, ((f_3.color3_.xyz * specks) * f_3.params.w) * (0.08 + (light_1 * 1.3)));
    color = _e165;
    metal::float3 _e166 = color;
    return metal::float4(_e166, f_3.color0_.w);
}

struct fillInput {
    metal::float2 at_1 [[user(loc0), center_perspective]];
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
    const Fill f = { pos, varyings.at_1, {}, varyings.box, varyings.moment, varyings.params, varyings.color0_, varyings.color1_, varyings.color2_, varyings.color3_, varyings.cut, varyings.opacity };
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
