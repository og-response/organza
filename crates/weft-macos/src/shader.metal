#include <metal_stdlib>
using namespace metal;

struct Instance {
    float4 rect;
    float4 data;
    float4 clip;
    uint color;
    uint border_color;
    float border;
    uint kind;
};

// a: viewport width and height in device pixels, layer offset in logical pixels.
// b: scale, atlas width, atlas height.
struct Uniforms {
    float4 a;
    float4 b;
};

struct VOut {
    float4 pos [[position]];
    float2 local;
    float2 size [[flat]];
    float4 clip [[flat]];
    float4 color [[flat]];
    float4 border_color [[flat]];
    float4 radii [[flat]];
    float border [[flat]];
    uint kind [[flat]];
    float scale [[flat]];
    float2 uv;
};

vertex VOut vs(uint vid [[vertex_id]], uint iid [[instance_id]],
               const device Instance* instances [[buffer(0)]],
               constant Uniforms& u [[buffer(1)]]) {
    Instance i = instances[iid];
    float2 corner = float2(float(vid & 1), float(vid >> 1));
    float2 p = (i.rect.xy + corner * i.rect.zw + u.a.zw) * u.b.x;
    VOut o;
    o.pos = float4(p.x / u.a.x * 2.0 - 1.0, 1.0 - p.y / u.a.y * 2.0, 0.0, 1.0);
    o.local = corner * i.rect.zw;
    o.size = i.rect.zw;
    o.clip = (i.clip + u.a.zwzw) * u.b.x;
    o.color = unpack_unorm4x8_to_float(i.color);
    o.border_color = unpack_unorm4x8_to_float(i.border_color);
    o.radii = i.data;
    o.border = i.border;
    o.kind = i.kind;
    o.scale = u.b.x;
    o.uv = (i.data.xy + corner * i.data.zw) / u.b.yz;
    return o;
}

float rounded_box(float2 p, float2 half_size, float r) {
    float2 q = abs(p) - half_size + r;
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
}

float corner_radius(float2 p, float4 radii) {
    // tl, tr, br, bl
    if (p.x < 0.0) {
        return p.y < 0.0 ? radii.x : radii.w;
    }
    return p.y < 0.0 ? radii.y : radii.z;
}

fragment float4 fs(VOut in [[stage_in]], texture2d<float> atlas [[texture(0)]]) {
    if (any(in.pos.xy < in.clip.xy) || any(in.pos.xy >= in.clip.zw)) {
        discard_fragment();
    }
    if (in.kind == 1) {
        constexpr sampler s(filter::nearest, address::clamp_to_edge);
        return in.color * atlas.sample(s, in.uv).r;
    }
    float2 half_size = in.size * 0.5;
    float2 p = in.local - half_size;
    if (in.kind == 2) {
        float blur = max(in.border, 0.5);
        float2 inner = half_size - blur * 1.5;
        float r = corner_radius(p, in.radii);
        float d = rounded_box(p, inner, min(r, min(inner.x, inner.y)));
        float a = 1.0 - smoothstep(-blur, blur, d);
        return in.color * a;
    }
    float r = corner_radius(p, in.radii);
    float d = rounded_box(p, half_size, r) * in.scale;
    float coverage = clamp(0.5 - d, 0.0, 1.0);
    if (coverage <= 0.0) {
        discard_fragment();
    }
    float4 color = in.color;
    if (in.border > 0.0) {
        float inner_r = max(r - in.border, 0.0);
        float di = rounded_box(p, half_size - in.border, inner_r) * in.scale;
        float in_border = clamp(0.5 + di, 0.0, 1.0);
        color = mix(in.color, in.border_color, in_border);
    }
    return color * coverage;
}
