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

float cloud(
    metal::float2 p_2
) {
    metal::float2 _e2 = turned(p_2, 0.6);
    metal::float2 q_1 = (_e2 * 2.03) + metal::float2(17.1);
    metal::float2 _e9 = turned(q_1, 0.6);
    metal::float2 r = (_e9 * 2.01) + metal::float2(9.7);
    float _e15 = noise(p_2);
    float _e18 = noise(q_1);
    float _e22 = noise(r);
    return ((_e15 * 0.57) + (_e18 * 0.285)) + (_e22 * 0.145);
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
    Fill f_4
) {
    metal::float2 half_ = 0.5 * f_4.box.xy;
    metal::float2 q_2 = (metal::abs(f_4.at - half_) - half_) + metal::float2(f_4.box.z);
    float edge = (metal::length(metal::max(q_2, metal::float2(0.0))) + metal::min(metal::max(q_2.x, q_2.y), 0.0)) - f_4.box.z;
    metal::float2 cut = metal::saturate((metal::min(f_4.at - f_4.cut.xy, f_4.cut.zw - f_4.at) * f_4.box.w) + metal::float2(0.5));
    return (metal::saturate(0.5 - (edge * f_4.box.w)) * cut.x) * cut.y;
}

metal::float2 layer(
    metal::float2 p_3,
    float t_1,
    float share,
    float px
) {
    metal::float2 light_1 = metal::float2(0.0);
    int k = 0;
    metal::float2 cell_5 = metal::floor(p_3);
    bool loop_init = true;
    while(true) {
        if (!loop_init) {
            int _e110 = k;
            k = as_type<int>(as_type<uint>(_e110) + as_type<uint>(1));
        }
        loop_init = false;
        int _e10 = k;
        if (_e10 < 4) {
        } else {
            break;
        }
        {
            int _e17 = k;
            int _e22 = k;
            metal::float2 at_1 = (cell_5 + metal::select(metal::float2(0.0), metal::float2(1.0), metal::bool2((_e17 & 1) == 1, (_e22 & 2) == 2))) - metal::step(metal::fract(p_3), metal::float2(0.5));
            metal::float2 _e35 = chances(at_1);
            metal::float2 apart = ((p_3 - at_1) - metal::float2(0.5)) - ((_e35 - metal::float2(0.5)) * 0.8);
            float _e49 = chance(at_1 + metal::float2(47.0));
            float _e57 = chance(at_1 + metal::float2(13.0));
            float shines = metal::step(1.0 - (0.62 * share), _e57);
            float bright = shines * (0.18 + ((((0.82 * _e49) * _e49) * _e49) * _e49));
            float away = metal::length(apart);
            float twinkle = 0.8 + (0.2 * metal::sin((t_1 * (0.7 + (_e35.x * 2.0))) + (_e35.y * TAU)));
            float core = metal::smoothstep(px * (1.3 + _e49), px * 0.2, away);
            float halo = ((((0.001 / ((away * away) + 0.001)) * metal::smoothstep(0.5, 0.0, away)) * _e49) * _e49) * _e49;
            metal::float2 _e101 = light_1;
            light_1 = _e101 + metal::float2(((core + (halo * 0.55)) * bright) * twinkle, halo * bright);
        }
    }
    metal::float2 _e113 = light_1;
    return _e113;
}

metal::float4 paint(
    Fill f_5
) {
    metal::float3 color = {};
    float cells = 6.0;
    float speed = 1.0;
    int k_1 = 0;
    float t_2 = f_5.moment.x;
    metal::float2 _e3 = middle(f_5);
    metal::float2 _e4 = pointer(f_5);
    metal::float2 lean = (_e4 * f_5.moment.w) * 0.06;
    metal::float2 way = metal::float2(t_2 * 0.01, t_2 * 0.004);
    metal::float2 q_3 = ((_e3 * 1.3) + (way * 1.5)) + (lean * 0.3);
    float _e26 = cloud(q_3 + metal::float2(4.0));
    float _e32 = cloud((q_3 * 1.1) - metal::float2(8.0));
    metal::float2 warp = metal::float2(_e26, _e32);
    float _e43 = cloud(((q_3 * 1.2) + (warp * 1.1)) + metal::float2(t_2 * 0.012));
    float thick = metal::smoothstep(-0.38, 0.62, _e43 + 0.06);
    float other = metal::smoothstep(-0.05, 0.6, warp.x);
    float lanes = metal::smoothstep(0.02, 0.3, metal::abs(warp.y + 0.05));
    metal::float4 _e62 = blend(f_5.color1_, f_5.color2_, other);
    metal::float3 hue = _e62.xyz;
    color = f_5.color0_.xyz;
    metal::float3 _e67 = color;
    metal::float3 _e80 = lit(_e67, ((((hue * hue) * thick) * (0.45 + (0.55 * lanes))) * 1.9) * f_5.params.y);
    color = _e80;
    bool loop_init_1 = true;
    while(true) {
        if (!loop_init_1) {
            int _e138 = k_1;
            k_1 = as_type<int>(as_type<uint>(_e138) + as_type<uint>(1));
        }
        loop_init_1 = false;
        int _e87 = k_1;
        if (_e87 < 3) {
        } else {
            break;
        }
        {
            float _e90 = cells;
            float _e91 = unit(f_5);
            float fit = metal::min(_e90, _e91 / 30.0);
            float _e95 = speed;
            float _e100 = speed;
            int _e104 = k_1;
            float _e112 = unit(f_5);
            metal::float2 _e114 = layer((((_e3 + ((way * _e95) * 2.0)) + (lean * _e100)) * fit) + metal::float2(static_cast<float>(_e104) * 31.7), t_2, f_5.params.w, fit / _e112);
            metal::float3 _e115 = color;
            float _e120 = speed;
            metal::float3 _e131 = lit(_e115, ((f_5.color3_.xyz * _e114.x) * ((1.4 / _e120) + 0.5)) + ((hue * _e114.y) * 0.8));
            color = _e131;
            float _e132 = cells;
            cells = _e132 * 1.75;
            float _e135 = speed;
            speed = _e135 * 0.6;
        }
    }
    metal::float3 _e141 = color;
    return metal::float4(_e141, f_5.color0_.w);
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
    float bright_1 = metal::dot(_e4.xyz, metal::float3(0.3, 0.59, 0.11));
    float grain = (((_e8.x + _e8.y) - 1.0) * f.params.z) * (0.12 + (bright_1 * (1.0 - bright_1)));
    metal::float3 rgb = metal::saturate((_e4.xyz + metal::float3(grain)) + metal::float3((_e8.x - 0.5) / 255.0));
    float alpha = metal::saturate(_e4.w) * covered;
    return fillOutput { metal::float4(rgb * alpha, alpha) };
}
