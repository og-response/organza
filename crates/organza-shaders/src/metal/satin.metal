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
    Fill f_3,
    float t_1
) {
    float at_1 = metal::saturate(t_1) * 3.0;
    metal::float4 _e10 = blend(f_3.color0_, f_3.color1_, metal::smoothstep(0.0, 1.0, at_1));
    metal::float4 _e15 = blend(_e10, f_3.color2_, metal::smoothstep(1.0, 2.0, at_1));
    metal::float4 _e20 = blend(_e15, f_3.color3_, metal::smoothstep(2.0, 3.0, at_1));
    return _e20;
}

metal::float3 lit(
    metal::float3 base,
    metal::float3 light
) {
    return metal::float3(1.0) - ((metal::float3(1.0) - metal::saturate(base)) * metal::exp(-(light)));
}

float coverage(
    Fill f_4,
    metal::float2 right,
    metal::float2 down
) {
    float across_edge = {};
    metal::float2 on_axis = {};
    metal::float2 across = {};
    bool local = {};
    metal::float2 half_ = 0.5 * f_4.box.xy;
    metal::float2 q_1 = (metal::abs(f_4.at - half_) - half_) + metal::float2(f_4.box.z);
    float edge = (metal::length(metal::max(q_1, metal::float2(0.0))) + metal::min(metal::max(q_1.x, q_1.y), 0.0)) - f_4.box.z;
    across_edge = f_4.box.w;
    on_axis = f_4.box.ww;
    if (f_4.box.w <= 0.0) {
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
        across = _e60 * metal::select(metal::float2(-1.0), metal::float2(1.0), f_4.at >= half_);
        metal::float2 _e69 = across;
        metal::float2 _e71 = across;
        across_edge = 1.0 / metal::max(metal::length(metal::float2(metal::dot(_e69, right), metal::dot(_e71, down))), 0.000001);
        on_axis = metal::float2(1.0) / metal::max(metal::float2(metal::length(metal::float2(right.x, down.x)), metal::length(metal::float2(right.y, down.y))), metal::float2(0.000001));
    }
    metal::float2 _e103 = on_axis;
    metal::float2 cut = metal::saturate((metal::min(f_4.at - f_4.cut.xy, f_4.cut.zw - f_4.at) * _e103) + metal::float2(0.5));
    float _e109 = across_edge;
    return (metal::saturate(0.5 - (edge * _e109)) * cut.x) * cut.y;
}

float cloth(
    metal::float2 p_1,
    float t_2
) {
    metal::float2 q = {};
    q = p_1;
    float _e4 = q.x;
    float _e6 = q.y;
    float _e16 = q.y;
    q.x = _e4 + ((0.42 * metal::sin((_e6 * 1.5) + (t_2 * 0.7))) + (0.16 * metal::sin(((_e16 * 3.7) - (t_2 * 0.9)) + 1.7)));
    float _e30 = q.y;
    float _e32 = q.x;
    float _e42 = q.x;
    q.y = _e30 + ((0.3 * metal::sin((_e32 * 1.9) - (t_2 * 0.5))) + (0.1 * metal::sin((_e42 * 4.3) + (t_2 * 0.8))));
    float _e54 = q.x;
    float _e58 = q.y;
    float long_ = metal::sin((_e54 * 4.2) + (0.9 * metal::sin((_e58 * 1.3) + (t_2 * 0.4))));
    float _e70 = q.x;
    float _e74 = q.y;
    float _e82 = q.y;
    float short_ = metal::sin((((_e70 * 9.7) + (_e74 * 1.9)) - (t_2 * 0.6)) + (1.6 * metal::sin(_e82 * 2.1)));
    return (0.5 * long_) + ((0.2 * short_) * (0.65 + (0.35 * long_)));
}

metal::float4 paint(
    Fill f_5
) {
    metal::float3 color = {};
    float t_3 = f_5.moment.x * 0.55;
    metal::float2 _e5 = middle(f_5);
    metal::float2 _e9 = turned(_e5 * 1.5, -0.6);
    float _e11 = cloth(_e9, t_3);
    float _e15 = cloth(_e9 + metal::float2(0.01, 0.0), t_3);
    float slope_x = (_e15 - _e11) / 0.01;
    float _e21 = cloth(_e9 + metal::float2(0.0, 0.01), t_3);
    float slope_y = (_e21 - _e11) / 0.01;
    metal::float3 n = metal::normalize(metal::float3((metal::float2(-(slope_x), -(slope_y)) * 0.42) * f_5.params.y, 1.0));
    metal::float3 light_1 = metal::float3(-0.621119, -0.42075804, 0.6611912);
    float toward = metal::dot(n, light_1);
    float soft = metal::pow(0.5 + (0.5 * toward), 2.2);
    float sheen = metal::pow(metal::saturate(metal::dot(n, metal::normalize(light_1 + metal::float3(0.0, 0.0, 1.0)))), 38.0);
    float edge_1 = metal::pow(1.0 - n.z, 1.6) * metal::saturate(toward + 0.35);
    float deep = metal::smoothstep(-0.75, 0.65, _e11);
    metal::float4 _e73 = palette(f_5, soft * (0.45 + (0.42 * deep)));
    color = _e73.xyz;
    metal::float3 _e76 = color;
    metal::float3 _e88 = lit(_e76, (f_5.color3_.xyz * (0.75 * sheen)) + (f_5.color2_.xyz * (0.4 * edge_1)));
    color = _e88;
    float thread_ = metal::sin((f_5.at.x + (f_5.at.y * 0.35)) * 2.1) * metal::sin((f_5.at.y - (f_5.at.x * 0.35)) * 2.1);
    metal::float3 _e110 = color;
    color = _e110 * (1.0 + ((thread_ * 0.03) * f_5.params.w));
    metal::float3 _e119 = color;
    metal::float4 _e120 = palette(f_5, deep);
    return metal::float4(_e119, _e120.w);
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
