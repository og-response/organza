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

int naga_mod(int lhs, int rhs) {
    int divisor = metal::select(rhs, 1, (lhs == (-2147483647 - 1) & rhs == -1) | (rhs == 0));
    return lhs - (lhs / divisor) * divisor;
}

int naga_div(int lhs, int rhs) {
    return lhs / metal::select(rhs, 1, (lhs == (-2147483647 - 1) & rhs == -1) | (rhs == 0));
}

float net(
    metal::float2 p_2,
    float t_2
) {
    float nearest = 8.0;
    float second = 8.0;
    int k = 0;
    metal::float2 cell_5 = metal::floor(p_2);
    metal::float2 q_2 = p_2 - cell_5;
    bool loop_init = true;
    while(true) {
        if (!loop_init) {
            int _e49 = k;
            k = as_type<int>(as_type<uint>(_e49) + as_type<uint>(1));
        }
        loop_init = false;
        int _e10 = k;
        if (_e10 < 9) {
        } else {
            break;
        }
        {
            int _e13 = k;
            int _e17 = k;
            metal::float2 by = metal::float2(static_cast<float>(naga_mod(_e13, 3)), static_cast<float>(naga_div(_e17, 3))) - metal::float2(1.0);
            metal::float2 _e26 = chances(cell_5 + by);
            metal::float2 lot = _e26 * TAU;
            metal::float2 apart = ((by + metal::float2(0.5)) + (0.38 * metal::sin(lot + (t_2 * metal::float2(0.9, 1.1))))) - q_2;
            float away = metal::length(apart);
            float _e43 = second;
            float _e44 = nearest;
            second = metal::min(_e43, metal::max(away, _e44));
            float _e47 = nearest;
            nearest = metal::min(_e47, away);
        }
    }
    float _e52 = second;
    float _e53 = nearest;
    float _e59 = nearest;
    return metal::exp(-((_e52 - _e53)) * 5.5) * (0.45 + (0.75 * _e59));
}

metal::float4 paint(
    Fill f_5
) {
    metal::float2 p_3 = {};
    float t_3 = f_5.moment.x * 0.9;
    metal::float2 _e5 = middle(f_5);
    p_3 = _e5 * 4.4;
    metal::float2 apart_1 = f_5.at - f_5.moment.yz;
    float away_1 = metal::length(apart_1);
    float ring = ((metal::sin((away_1 * 0.085) - (f_5.moment.x * 5.0)) * metal::exp(-(away_1) / 110.0)) * metal::smoothstep(0.0, 45.0, away_1)) * f_5.moment.w;
    metal::float2 _e34 = p_3;
    p_3 = _e34 + (((apart_1 / metal::float2(metal::max(away_1, 1.0))) * ring) * 0.16);
    metal::float2 _e43 = p_3;
    float _e45 = p_3.y;
    float _e53 = p_3.x;
    metal::float2 _e63 = p_3;
    float _e70 = noise((_e63 * 0.9) + metal::float2(t_3 * 0.2));
    p_3 = _e43 + ((0.24 * metal::float2(metal::sin((_e45 * 1.9) + (t_3 * 0.7)), metal::cos((_e53 * 1.7) - (t_3 * 0.6)))) + metal::float2(0.2 * _e70));
    metal::float2 _e76 = p_3;
    float _e77 = net(_e76, t_3);
    metal::float2 _e78 = p_3;
    metal::float2 _e80 = turned(_e78, 0.8);
    float _e88 = net((_e80 * 1.45) + metal::float2(7.0), t_3 * 1.15);
    float light_1 = ((_e77 * 0.8) + (_e88 * 0.45)) + ((_e77 * _e88) * 0.5);
    float sharp = 2.0 * metal::max(f_5.params.w, 0.1);
    metal::float3 net_1 = metal::pow(metal::float3(metal::saturate(light_1 * 1.02)), metal::float3(sharp * 1.12, sharp, sharp * 0.9));
    float far = metal::smoothstep(0.0, 1.0, light_1);
    metal::float2 _e117 = p_3;
    float _e124 = noise((_e117 * 0.25) + metal::float2(t_3 * 0.03));
    float depth = 0.5 + (0.5 * _e124);
    float slant = 1.0 - (f_5.at.y / f_5.box.y);
    metal::float4 _e146 = palette(f_5, ((0.06 + (0.3 * depth)) + (0.24 * slant)) + (0.16 * far));
    metal::float3 base_1 = _e146.xyz;
    metal::float3 sun = (net_1 * f_5.color3_.xyz) * (0.65 + (0.75 * slant));
    metal::float3 _e167 = lit(base_1, ((sun * 1.3) + metal::float3(metal::max(ring, 0.0) * 0.12)) * f_5.params.y);
    return metal::float4(_e167, f_5.color0_.w);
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
