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

metal::int2 naga_f2i32(metal::float2 value) {
    return static_cast<metal::int2>(metal::clamp(value, -2147483600.0, 2147483500.0));
}

uint stirred(
    metal::float2 cell
) {
    uint bits = {};
    metal::uint2 at_1 = static_cast<metal::uint2>(naga_f2i32(cell));
    bits = ((at_1.x * 2748931179u) + (at_1.y * 1603150295u)) + 745650255u;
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
    Fill f_2,
    metal::float2 right,
    metal::float2 down
) {
    float across_edge = {};
    metal::float2 on_axis = {};
    metal::float2 across = {};
    bool local = {};
    metal::float2 half_ = 0.5 * f_2.box.xy;
    metal::float2 q_1 = (metal::abs(f_2.at - half_) - half_) + metal::float2(f_2.box.z);
    float edge = (metal::length(metal::max(q_1, metal::float2(0.0))) + metal::min(metal::max(q_1.x, q_1.y), 0.0)) - f_2.box.z;
    across_edge = f_2.box.w;
    on_axis = f_2.box.ww;
    if (f_2.box.w <= 0.0) {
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
        across = _e60 * metal::select(metal::float2(-1.0), metal::float2(1.0), f_2.at >= half_);
        metal::float2 _e69 = across;
        metal::float2 _e71 = across;
        across_edge = 1.0 / metal::max(metal::length(metal::float2(metal::dot(_e69, right), metal::dot(_e71, down))), 0.000001);
        on_axis = metal::float2(1.0) / metal::max(metal::float2(metal::length(metal::float2(right.x, down.x)), metal::length(metal::float2(right.y, down.y))), metal::float2(0.000001));
    }
    metal::float2 _e103 = on_axis;
    metal::float2 cut = metal::saturate((metal::min(f_2.at - f_2.cut.xy, f_2.cut.zw - f_2.at) * _e103) + metal::float2(0.5));
    float _e109 = across_edge;
    return (metal::saturate(0.5 - (edge * _e109)) * cut.x) * cut.y;
}

float dust(
    metal::float2 at,
    float t_1,
    float cell_size,
    float seed
) {
    metal::float2 q_2 = at + metal::float2((metal::sin((t_1 * 0.31) + seed) * 22.0) + (t_1 * 3.0), t_1 * (5.0 + seed));
    metal::float2 cell_5 = metal::floor(q_2 / metal::float2(cell_size));
    metal::float2 _e25 = chances(cell_5 + metal::float2(seed * 17.0));
    metal::float2 apart = q_2 - (((cell_5 + metal::float2(0.2)) + (0.6 * _e25)) * cell_size);
    float life = 0.5 + (0.5 * metal::sin((t_1 * (0.6 + _e25.x)) + (_e25.y * TAU)));
    float _e56 = chance(cell_5 + metal::float2(seed));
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
    const Fill told = { pos, varyings.at_1, {}, varyings.box, varyings.moment, varyings.params, varyings.color0_, varyings.color1_, varyings.color2_, varyings.color3_, varyings.cut, varyings.opacity };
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
