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
    metal::float2 q = (metal::abs(f_4.at - half_) - half_) + metal::float2(f_4.box.z);
    float edge = (metal::length(metal::max(q, metal::float2(0.0))) + metal::min(metal::max(q.x, q.y), 0.0)) - f_4.box.z;
    metal::float2 cut = metal::saturate((metal::min(f_4.at - f_4.cut.xy, f_4.cut.zw - f_4.at) * f_4.box.w) + metal::float2(0.5));
    return (metal::saturate(0.5 - (edge * f_4.box.w)) * cut.x) * cut.y;
}

metal::float4 paint(
    Fill f_5
) {
    metal::float3 light_1 = metal::float3(0.0);
    int k = 0;
    float y = {};
    float t_1 = f_5.moment.x * 0.5;
    float _e5 = unit(f_5);
    metal::float2 _e6 = middle(f_5);
    metal::float2 _e7 = pointer(f_5);
    float pull = f_5.moment.w * metal::exp(-(metal::pow((_e6.x - _e7.x) * 3.2, 2.0)));
    float ends = metal::smoothstep(0.0, 0.18, f_5.at.x / f_5.box.x) * metal::smoothstep(1.0, 0.82, f_5.at.x / f_5.box.x);
    float thick = metal::max(f_5.params.w, 0.1);
    bool loop_init = true;
    while(true) {
        if (!loop_init) {
            int _e239 = k;
            k = as_type<int>(as_type<uint>(_e239) + as_type<uint>(1));
        }
        loop_init = false;
        int _e46 = k;
        if (_e46 < 26) {
        } else {
            break;
        }
        {
            int _e49 = k;
            float s = static_cast<float>(_e49) / 25.0;
            float phase = s * 2.6;
            float swing = ((metal::sin(((_e6.x * 2.3) + (t_1 * 0.9)) + phase) * 0.17) + (metal::sin(((_e6.x * 4.1) - (t_1 * 0.7)) + (phase * 1.7)) * 0.075)) + (metal::sin(((_e6.x * 1.1) - (t_1 * 0.5)) + (phase * 0.6)) * 0.12);
            float slope = ((metal::cos(((_e6.x * 2.3) + (t_1 * 0.9)) + phase) * 0.391) + (metal::cos(((_e6.x * 4.1) - (t_1 * 0.7)) + (phase * 1.7)) * 0.3075)) + (metal::cos(((_e6.x * 1.1) - (t_1 * 0.5)) + (phase * 0.6)) * 0.132);
            float spread = (s - 0.5) * (0.34 + (0.2 * metal::sin((_e6.x * 1.3) + (t_1 * 0.4))));
            y = (swing * f_5.params.y) + spread;
            float _e146 = y;
            float _e148 = y;
            float _e152 = y;
            y = _e146 + ((((_e7.y - _e148) * pull) * metal::exp(-(metal::pow((_e7.y - _e152) * 3.0, 2.0)))) * 0.55);
            float _e165 = y;
            float away = (metal::abs(_e6.y - _e165) * _e5) / metal::sqrt(1.0 + (((slope * slope) * f_5.params.y) * f_5.params.y));
            float core = metal::saturate((((0.55 * thick) - away) * f_5.box.w) + 0.5);
            float glow = (0.9 * thick) / (((away * away) * 0.22) + (2.4 * thick));
            metal::float4 _e202 = blend(f_5.color1_, f_5.color2_, s * 2.0);
            metal::float4 _e208 = blend(_e202, f_5.color3_, (s * 2.0) - 1.0);
            metal::float3 hue = _e208.xyz;
            float beat = 0.35 + (0.95 * (0.5 + (0.5 * metal::sin(((_e6.x * 3.0) - (t_1 * 1.6)) + (s * 9.0)))));
            metal::float3 _e228 = light_1;
            light_1 = _e228 + (((hue * metal::sqrt(hue)) * ((core * 1.5) + (glow * 0.3))) * beat);
        }
    }
    metal::float3 ground = f_5.color0_.xyz * (1.0 + (0.3 * (0.5 - (f_5.at.y / f_5.box.y))));
    metal::float3 _e256 = light_1;
    metal::float3 _e260 = lit(ground, (_e256 * ends) * 1.15);
    return metal::float4(_e260, f_5.color0_.w);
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
