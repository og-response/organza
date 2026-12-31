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

metal::float2 chances(
    metal::float2 cell_1
) {
    uint _e1 = stirred(cell_1);
    return metal::float2(static_cast<float>(_e1 & 65535u), static_cast<float>(_e1 >> 16u)) / metal::float2(65536.0);
}

metal::float4 blend(
    metal::float4 a,
    metal::float4 b,
    float t
) {
    float w = metal::saturate(t);
    return metal::float4(metal::sqrt(metal::mix(a.xyz * a.xyz, b.xyz * b.xyz, w)), metal::mix(a.w, b.w, w));
}

metal::float4 palette(
    Fill f_4,
    float t_1
) {
    float at_1 = metal::saturate(t_1) * 3.0;
    metal::float4 _e10 = blend(f_4.color0_, f_4.color1_, metal::smoothstep(0.0, 1.0, at_1));
    metal::float4 _e15 = blend(_e10, f_4.color2_, metal::smoothstep(1.0, 2.0, at_1));
    metal::float4 _e20 = blend(_e15, f_4.color3_, metal::smoothstep(2.0, 3.0, at_1));
    return _e20;
}

float coverage(
    Fill f_5,
    metal::float2 right,
    metal::float2 down
) {
    float across_edge = {};
    metal::float2 on_axis = {};
    metal::float2 across = {};
    bool local = {};
    metal::float2 half_ = 0.5 * f_5.box.xy;
    metal::float2 q_1 = (metal::abs(f_5.at - half_) - half_) + metal::float2(f_5.box.z);
    float edge = (metal::length(metal::max(q_1, metal::float2(0.0))) + metal::min(metal::max(q_1.x, q_1.y), 0.0)) - f_5.box.z;
    across_edge = f_5.box.w;
    on_axis = f_5.box.ww;
    if (f_5.box.w <= 0.0) {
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
        across = _e60 * metal::select(metal::float2(-1.0), metal::float2(1.0), f_5.at >= half_);
        metal::float2 _e69 = across;
        metal::float2 _e71 = across;
        across_edge = 1.0 / metal::max(metal::length(metal::float2(metal::dot(_e69, right), metal::dot(_e71, down))), 0.000001);
        on_axis = metal::float2(1.0) / metal::max(metal::float2(metal::length(metal::float2(right.x, down.x)), metal::length(metal::float2(right.y, down.y))), metal::float2(0.000001));
    }
    metal::float2 _e103 = on_axis;
    metal::float2 cut = metal::saturate((metal::min(f_5.at - f_5.cut.xy, f_5.cut.zw - f_5.at) * _e103) + metal::float2(0.5));
    float _e109 = across_edge;
    return (metal::saturate(0.5 - (edge * _e109)) * cut.x) * cut.y;
}

float surface(
    metal::float2 p,
    float t_2
) {
    metal::float2 q = {};
    q = p;
    metal::float2 _e3 = q;
    float _e5 = q.y;
    float _e13 = q.x;
    q = _e3 + (0.3 * metal::float2(metal::sin((_e5 * 2.3) + (t_2 * 0.8)), metal::cos((_e13 * 1.9) - (t_2 * 0.7))));
    metal::float2 _e24 = q;
    float _e26 = q.y;
    float _e36 = q.x;
    q = _e24 + (0.17 * metal::float2(metal::sin(((_e26 * 4.1) - (t_2 * 0.9)) + 1.3), metal::cos(((_e36 * 3.7) + (t_2 * 0.6)) + 0.7)));
    metal::float2 _e49 = q;
    float _e51 = q.y;
    float _e59 = q.x;
    q = _e49 + (0.09 * metal::float2(metal::sin((_e51 * 7.7) + (t_2 * 0.7)), metal::cos((_e59 * 8.3) - (t_2 * 0.5))));
    float _e71 = q.x;
    float _e75 = q.y;
    float _e83 = q.y;
    float _e87 = q.x;
    return (metal::sin((_e71 * 2.7) + (_e75 * 1.1)) * 0.5) + (metal::cos(((_e83 * 3.1) - (_e87 * 0.7)) + (t_2 * 0.3)) * 0.5);
}

float room(
    metal::float3 n
) {
    float up = (-(n.y) * 0.8) - (n.x * 0.35);
    float window = metal::smoothstep(0.1, 0.26, up) * (1.0 - metal::smoothstep(0.52, 0.66, up));
    float sky = metal::smoothstep(0.55, 1.05, up) * 0.55;
    float floor = metal::smoothstep(-0.2, -0.75, up) * 0.42;
    float strip = metal::smoothstep(0.05, 0.0, metal::abs(up + 0.42)) * 0.55;
    return metal::saturate((((0.1 + (0.8 * window)) + sky) + floor) + strip);
}

metal::float4 paint(
    Fill f_6
) {
    float t_3 = f_6.moment.x * 0.55;
    metal::float2 _e5 = middle(f_6);
    metal::float2 p_1 = _e5 * 1.45;
    metal::float2 _e8 = pointer(f_6);
    metal::float2 apart = p_1 - (_e8 * 1.45);
    float dent = metal::exp(-(metal::dot(apart, apart)) * 7.0) * f_6.moment.w;
    float _e21 = surface(p_1, t_3);
    float _e25 = surface(p_1 + metal::float2(0.008, 0.0), t_3);
    float slope_x = (_e25 - _e21) / 0.008;
    float _e31 = surface(p_1 + metal::float2(0.0, 0.008), t_3);
    float slope_y = (_e31 - _e21) / 0.008;
    metal::float2 tilt = ((metal::float2(-(slope_x), -(slope_y)) * 0.4) - ((apart * dent) * 3.5)) * f_6.params.y;
    metal::float3 n_1 = metal::normalize(metal::float3(tilt, 1.0));
    metal::float3 mirror = metal::float3((2.0 * n_1.z) * n_1.xy, ((2.0 * n_1.z) * n_1.z) - 1.0);
    float split = 0.016 * f_6.params.w;
    float _e70 = room(mirror + metal::float3(0.0, split, 0.0));
    float _e71 = room(mirror);
    float _e76 = room(mirror - metal::float3(0.0, split, 0.0));
    metal::float3 light = metal::float3(_e70, _e71, _e76);
    float rim = metal::pow(1.0 - n_1.z, 3.0) * 0.5;
    metal::float4 _e87 = palette(f_6, light.x + rim);
    metal::float4 _e91 = palette(f_6, light.y + rim);
    metal::float4 _e95 = palette(f_6, light.z + rim);
    metal::float3 base = metal::float3(_e87.x, _e91.y, _e95.z);
    metal::float4 _e99 = palette(f_6, light.y);
    return metal::float4(base, _e99.w);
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
