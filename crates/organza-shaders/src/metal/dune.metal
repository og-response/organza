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

metal::float3 lit(
    metal::float3 base,
    metal::float3 light
) {
    return metal::float3(1.0) - ((metal::float3(1.0) - metal::saturate(base)) * metal::exp(-(light)));
}

float coverage(
    Fill f_3,
    metal::float2 right,
    metal::float2 down
) {
    float across_edge = {};
    metal::float2 on_axis = {};
    metal::float2 across = {};
    bool local = {};
    metal::float2 half_ = 0.5 * f_3.box.xy;
    metal::float2 q = (metal::abs(f_3.at - half_) - half_) + metal::float2(f_3.box.z);
    float edge = (metal::length(metal::max(q, metal::float2(0.0))) + metal::min(metal::max(q.x, q.y), 0.0)) - f_3.box.z;
    across_edge = f_3.box.w;
    on_axis = f_3.box.ww;
    if (f_3.box.w <= 0.0) {
        across = (q.x > q.y) ? metal::float2(1.0, 0.0) : metal::float2(0.0, 1.0);
        if (q.x > 0.0) {
            local = q.y > 0.0;
        } else {
            local = false;
        }
        bool _e58 = local;
        if (_e58) {
            across = metal::normalize(q);
        }
        metal::float2 _e60 = across;
        across = _e60 * metal::select(metal::float2(-1.0), metal::float2(1.0), f_3.at >= half_);
        metal::float2 _e69 = across;
        metal::float2 _e71 = across;
        across_edge = 1.0 / metal::max(metal::length(metal::float2(metal::dot(_e69, right), metal::dot(_e71, down))), 0.000001);
        on_axis = metal::float2(1.0) / metal::max(metal::float2(metal::length(metal::float2(right.x, down.x)), metal::length(metal::float2(right.y, down.y))), metal::float2(0.000001));
    }
    metal::float2 _e103 = on_axis;
    metal::float2 cut = metal::saturate((metal::min(f_3.at - f_3.cut.xy, f_3.cut.zw - f_3.at) * _e103) + metal::float2(0.5));
    float _e109 = across_edge;
    return (metal::saturate(0.5 - (edge * _e109)) * cut.x) * cut.y;
}

metal::float4 paint(
    Fill f_4
) {
    metal::float3 color = {};
    int k = 0;
    float t_1 = f_4.moment.x * 0.2;
    metal::float2 _e5 = middle(f_4);
    float down_1 = f_4.at.y / f_4.box.y;
    float sun = metal::length(_e5 - metal::float2(0.32, -0.34));
    metal::float4 _e22 = blend(f_4.color0_, f_4.color1_, (down_1 * 0.9) + 0.1);
    color = _e22.xyz;
    metal::float3 _e25 = color;
    metal::float3 _e36 = lit(_e25, (f_4.color3_.xyz * metal::exp((-(sun) * sun) * 9.0)) * 0.55);
    color = _e36;
    bool loop_init = true;
    while(true) {
        if (!loop_init) {
            int _e160 = k;
            k = as_type<int>(as_type<uint>(_e160) + as_type<uint>(1));
        }
        loop_init = false;
        int _e39 = k;
        if (_e39 < 5) {
        } else {
            break;
        }
        {
            int _e42 = k;
            float s = static_cast<float>(_e42) / 4.0;
            float x = (_e5.x * (1.5 - (0.5 * s))) + (s * 5.3);
            float ridge = (metal::sin(((x * 1.9) + (t_1 * (0.5 + s))) + (s * 4.0)) * 0.105) + (metal::sin(((x * 3.3) - (t_1 * (0.4 + (0.5 * s)))) + (s * 9.0)) * 0.04);
            float top = (-0.17 + (s * 0.44)) - (ridge * f_4.params.y);
            float inside = _e5.y - top;
            float _e92 = unit(f_4);
            float edge_1 = metal::saturate((((inside * _e92) * f_4.box.w) * 0.5) + 0.5);
            float falls = metal::exp((-(metal::max(inside, 0.0)) * (7.5 - (3.0 * s))) / metal::max(f_4.params.w, 0.05));
            float soft = 0.5 + (0.5 * metal::sin(((x * 5.1) + (inside * 13.0)) - (t_1 * 1.1)));
            metal::float4 _e135 = blend(f_4.color1_, f_4.color2_, 0.25 + (0.75 * s));
            metal::float3 hill = _e135.xyz;
            metal::float3 shade = hill * (0.42 + ((0.26 * soft) * falls));
            metal::float4 _e149 = blend(f_4.color2_, f_4.color3_, 0.55 - (0.35 * s));
            metal::float3 _e157 = lit(shade, (_e149.xyz * falls) * (1.0 - (0.3 * s)));
            metal::float3 _e158 = color;
            color = metal::mix(_e158, _e157, edge_1);
        }
    }
    metal::float3 _e163 = color;
    return metal::float4(_e163, f_4.color0_.w);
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
    metal::float2 down_2 = metal::dfdy(told.at);
    float _e5 = coverage(told, right_1, down_2);
    float covered = _e5 * told.opacity;
    f = told;
    if (told.box.w <= 0.0) {
        f.box.w = 1.0 / metal::sqrt(metal::max(metal::abs((right_1.x * down_2.y) - (right_1.y * down_2.x)), 0.000000001));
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
