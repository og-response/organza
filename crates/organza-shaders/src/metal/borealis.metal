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
    Fill f_3,
    metal::float2 right,
    metal::float2 down
) {
    float across_edge = {};
    metal::float2 on_axis = {};
    metal::float2 across = {};
    bool local = {};
    metal::float2 half_ = 0.5 * f_3.box.xy;
    metal::float2 q_1 = (metal::abs(f_3.at - half_) - half_) + metal::float2(f_3.box.z);
    float edge = (metal::length(metal::max(q_1, metal::float2(0.0))) + metal::min(metal::max(q_1.x, q_1.y), 0.0)) - f_3.box.z;
    across_edge = f_3.box.w;
    on_axis = f_3.box.ww;
    if (f_3.box.w <= 0.0) {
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

float stars(
    metal::float2 at,
    float t_1,
    float share
) {
    metal::float2 cell_5 = metal::floor(at / metal::float2(26.0));
    metal::float2 _e10 = chances(cell_5 + metal::float2(3.0));
    metal::float2 apart = at - (((cell_5 + metal::float2(0.15)) + (0.7 * _e10)) * 26.0);
    float _e23 = chance(cell_5 + metal::float2(91.0));
    float shines = metal::step(1.0 - (0.34 * share), _e23);
    float twinkle = 0.65 + (0.35 * metal::sin((t_1 * (1.0 + (2.0 * _e10.x))) + (_e10.y * TAU)));
    return ((shines * twinkle) * metal::smoothstep(1.25, 0.1, metal::length(apart))) * (0.25 + ((0.75 * _e10.x) * _e10.x));
}

metal::float2 curtain(
    metal::float2 p_1,
    float t_2,
    float depth
) {
    float _e13 = noise(metal::float2((p_1.x * 0.85) + (depth * 7.3), (t_2 * 0.16) + depth));
    float _e28 = noise(metal::float2((p_1.x * 2.3) - (t_2 * 0.1), (depth * 3.1) + (t_2 * 0.11)));
    float bend = (_e13 * 0.42) + (_e28 * 0.13);
    float foot = (0.24 - (depth * 0.2)) + bend;
    float up = foot - p_1.y;
    float _e54 = noise(metal::float2(((p_1.x * 11.0) + (bend * 9.0)) + (t_2 * 0.35), (t_2 * 0.22) + (depth * 5.0)));
    float _e74 = noise(metal::float2(((p_1.x * 29.0) - (bend * 14.0)) - (t_2 * 0.5), (depth * 11.0) + (t_2 * 0.3)));
    float rays = (0.62 + (0.38 * _e54)) + (0.22 * _e74);
    float _e90 = noise(metal::float2((p_1.x * 0.9) - (t_2 * 0.13), (depth * 9.0) + (t_2 * 0.07)));
    float patch = metal::smoothstep(-0.55, 0.65, _e90 + 0.12);
    float below = metal::smoothstep(-0.07, 0.035, up);
    float light_1 = ((below * (metal::exp(-(metal::max(up, 0.0)) * (2.9 - depth)) + (0.55 * metal::exp(-(metal::max(up, 0.0)) * 13.0)))) * rays) * patch;
    return metal::float2(metal::max(light_1, 0.0), metal::saturate(up * 1.7));
}

metal::float4 paint(
    Fill f_4
) {
    metal::float3 color = {};
    int k = 0;
    float t_3 = f_4.moment.x * 0.9;
    metal::float2 _e5 = middle(f_4);
    float down_1 = f_4.at.y / f_4.box.y;
    color = f_4.color0_.xyz * (0.55 + (0.75 * down_1));
    metal::float3 _e19 = color;
    color = _e19 + ((f_4.color1_.xyz * 0.1) * metal::smoothstep(0.45, 1.05, down_1));
    metal::float3 _e29 = color;
    float _e37 = stars(f_4.at, t_3, f_4.params.w);
    color = _e29 + ((metal::float3(0.85, 0.92, 1.0) * _e37) * (1.0 - (0.6 * down_1)));
    bool loop_init = true;
    while(true) {
        if (!loop_init) {
            int _e83 = k;
            k = as_type<int>(as_type<uint>(_e83) + as_type<uint>(1));
        }
        loop_init = false;
        int _e47 = k;
        if (_e47 < 3) {
        } else {
            break;
        }
        {
            int _e50 = k;
            float depth_1 = static_cast<float>(_e50) * 0.5;
            metal::float2 _e54 = curtain(_e5, t_3, depth_1);
            metal::float4 _e60 = blend(f_4.color1_, f_4.color2_, _e54.y * 1.9);
            metal::float4 _e67 = blend(_e60, f_4.color3_, (_e54.y * 1.9) - 0.75);
            metal::float3 hue = _e67.xyz;
            metal::float3 _e69 = color;
            metal::float3 _e82 = lit(_e69, (((hue * metal::sqrt(hue)) * _e54.x) * (2.1 - (depth_1 * 0.8))) * f_4.params.y);
            color = _e82;
        }
    }
    metal::float3 _e86 = color;
    return metal::float4(_e86, f_4.color0_.w);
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
