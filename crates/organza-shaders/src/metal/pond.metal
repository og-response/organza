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
    Fill f_1
) {
    metal::float2 half_ = 0.5 * f_1.box.xy;
    metal::float2 q_1 = (metal::abs(f_1.at - half_) - half_) + metal::float2(f_1.box.z);
    float edge = (metal::length(metal::max(q_1, metal::float2(0.0))) + metal::min(metal::max(q_1.x, q_1.y), 0.0)) - f_1.box.z;
    metal::float2 cut = metal::saturate((metal::min(f_1.at - f_1.cut.xy, f_1.cut.zw - f_1.at) * f_1.box.w) + metal::float2(0.5));
    return (metal::saturate(0.5 - (edge * f_1.box.w)) * cut.x) * cut.y;
}

float swell(
    metal::float2 p_3,
    float t_1
) {
    float _e15 = noise((p_3 * 1.4) + metal::float2(t_1 * 0.12));
    float one = metal::sin((metal::dot(p_3, metal::float2(4.1, 2.3)) - (t_1 * 1.3)) + (1.6 * _e15));
    float _e36 = noise(((p_3 * 1.1) - metal::float2(t_1 * 0.1)) + metal::float2(5.0));
    float two = metal::sin((metal::dot(p_3, metal::float2(-2.7, 4.9)) - (t_1 * 0.9)) + (1.2 * _e36));
    float ring = metal::sin((metal::length(p_3 - metal::float2(0.35, -0.25)) * 9.0) - (t_1 * 1.7));
    return ((((one * 0.45) + (two * 0.35)) + (ring * 0.2)) * 0.5) + 0.5;
}

metal::float4 paint(
    Fill f_2
) {
    float h = {};
    float step = (22.0 * metal::max(f_2.params.w, 0.2)) * metal::max(f_2.params.x, 0.05);
    metal::float2 start = (0.5 * f_2.box.xy) - metal::float2(0.5 * step);
    metal::float2 cell_4 = metal::rint((f_2.at - start) / metal::float2(step));
    metal::float2 centre = start + (cell_4 * step);
    float size = metal::sqrt(f_2.box.x * f_2.box.y);
    metal::float2 p_4 = (centre - (0.5 * f_2.box.xy)) / metal::float2(size);
    float _e42 = swell(p_4, f_2.moment.x);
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
