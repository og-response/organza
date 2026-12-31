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
    Fill f_1,
    float t_1
) {
    float at_1 = metal::saturate(t_1) * 3.0;
    metal::float4 _e10 = blend(f_1.color0_, f_1.color1_, metal::smoothstep(0.0, 1.0, at_1));
    metal::float4 _e15 = blend(_e10, f_1.color2_, metal::smoothstep(1.0, 2.0, at_1));
    metal::float4 _e20 = blend(_e15, f_1.color3_, metal::smoothstep(2.0, 3.0, at_1));
    return _e20;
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

metal::float4 paint(
    Fill f_3
) {
    metal::float3 ink = {};
    float t_2 = f_3.moment.x;
    float loud = metal::clamp(f_3.params.y, 0.0, 1.5);
    float half_1 = (0.5 * metal::min(f_3.box.x, f_3.box.y)) * metal::max(f_3.params.x, 0.01);
    metal::float2 p_2 = (f_3.at - (0.5 * f_3.box.xy)) / metal::float2(half_1);
    float far = metal::length(p_2);
    metal::float2 way = p_2 / metal::float2(metal::max(far, 0.0001));
    float _e40 = noise((way * 0.75) + metal::float2(t_2 * 0.5, 3.1));
    float _e49 = noise((way * 1.5) + metal::float2(7.7, -(t_2) * 0.8));
    float wave = _e40 + (0.35 * _e49);
    float edge_1 = 0.6 * ((1.0 + (0.11 * loud)) + ((0.05 + (0.16 * loud)) * wave));
    float inside = far / edge_1;
    metal::float2 lens = (p_2 / metal::float2(edge_1)) * (1.0 - (0.38 * metal::sqrt(metal::max(1.0 - (inside * inside), 0.0))));
    metal::float2 _e86 = turned(lens, (f_3.params.w * (1.0 - inside)) * 2.6);
    metal::float2 q_2 = (_e86 * 0.62) + metal::float2(0.0, t_2 * 0.13);
    float _e99 = noise(q_2 + metal::float2(t_2 * 0.23, 1.7));
    float _e106 = noise(q_2 + metal::float2(5.2, -(t_2) * 0.2));
    metal::float2 fold = metal::float2(_e99, _e106);
    float _e119 = noise(((q_2 * 0.8) + (fold * 0.9)) + metal::float2(-(t_2) * 0.14, 9.4));
    float _e130 = noise(((q_2 * 1.1) - (fold * 1.1)) + metal::float2(3.3, t_2 * 0.17));
    metal::float4 _e138 = palette(f_3, (0.42 + (0.8 * _e119)) + (0.3 * _e130));
    ink = _e138.xyz;
    metal::float3 _e141 = ink;
    metal::float3 _e157 = lit(_e141, ((metal::mix(f_3.color2_.xyz, f_3.color3_.xyz, 0.5) * loud) * 0.55) * metal::exp((-(inside) * inside) * 3.0));
    ink = _e157;
    metal::float3 n = metal::float3(p_2 / metal::float2(edge_1), metal::sqrt(metal::max(1.0 - (inside * inside), 0.0)));
    metal::float3 light_1 = metal::float3(-0.4478998, -0.64696634, 0.6171064);
    float facing = metal::dot(n, light_1);
    metal::float3 _e172 = ink;
    ink = _e172 * (0.62 + (0.45 * metal::smoothstep(-0.6, 0.9, facing)));
    float rim = metal::pow(1.0 - n.z, 3.0);
    metal::float3 _e186 = ink;
    metal::float3 _e202 = lit(_e186, (metal::mix(f_3.color2_.xyz, f_3.color3_.xyz, 0.5) * rim) * (0.35 + (0.9 * metal::smoothstep(0.2, -0.9, facing))));
    ink = _e202;
    float shine = (metal::pow(metal::max(facing, 0.0), 26.0) * 0.55) + (metal::pow(metal::max(facing, 0.0), 160.0) * 0.7);
    metal::float3 _e216 = ink;
    metal::float3 _e218 = lit(_e216, metal::float3(shine));
    ink = _e218;
    float soft = 1.0 / metal::max(half_1 * f_3.box.w, 1.0);
    float body = metal::saturate(0.5 + ((edge_1 - far) / soft));
    float out = metal::max(far - edge_1, 0.0);
    float glow = (metal::exp(-(out) * (9.0 - (3.5 * metal::min(loud, 1.0)))) * (0.16 + (0.42 * metal::min(loud, 1.0)))) * metal::smoothstep(1.0, 0.72, far);
    float _e262 = noise((way * 0.9) + metal::float2(t_2 * 0.3));
    metal::float4 _e267 = blend(f_3.color1_, f_3.color2_, 0.5 + (0.5 * _e262));
    metal::float3 halo = _e267.xyz;
    float alpha = body + (glow * (1.0 - body));
    metal::float3 _e273 = ink;
    return metal::float4(((_e273 * body) + ((halo * glow) * (1.0 - body))) / metal::float3(metal::max(alpha, 0.0001)), alpha);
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
    float alpha_1 = metal::saturate(_e29.w) * covered;
    return fillOutput { metal::float4(rgb * alpha_1, alpha_1) };
}
