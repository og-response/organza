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
// b: scale, mask atlas width, mask atlas height, zoom of the layer (1 unless a transform scales it).
// c: colour atlas width and height, which is square, and the opacity the colours of the call are multiplied by.
struct Uniforms {
    float4 a;
    float4 b;
    float4 c;
};

struct VOut {
    float4 pos [[position]];
    float2 local;
    float2 size [[flat]];
    float4 clip [[flat]];
    float4 color [[flat]];
    float4 border_color [[flat]];
    float4 radii [[flat]];
    float4 extra [[flat]];
    float2 world;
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
    // The box the instance covers, in layer coordinates. Strokes, polygons
    // and arcs cover their bounds and one more pixel for the smoothed edge.
    float4 box = i.rect;
    float zoom = u.b.w;
    float px = 1.0 / (u.b.x * zoom);
    if (i.kind == 3) {
        float pad = i.data.x + px;
        float2 lo = min(i.rect.xy, i.rect.zw) - pad;
        float2 hi = max(i.rect.xy, i.rect.zw) + pad;
        box = float4(lo, hi - lo);
    } else if (i.kind == 4) {
        float2 lo = min(min(i.rect.xy, i.rect.zw), min(i.data.xy, i.data.zw)) - px;
        float2 hi = max(max(i.rect.xy, i.rect.zw), max(i.data.xy, i.data.zw)) + px;
        box = float4(lo, hi - lo);
    } else if (i.kind == 5) {
        float r = i.rect.z + i.rect.w + px;
        box = float4(i.rect.xy - r, 2.0 * r, 2.0 * r);
    }
    float2 world = box.xy + corner * box.zw;
    float2 p = (u.a.zw + world * zoom) * u.b.x;
    VOut o;
    o.pos = float4(p.x / u.a.x * 2.0 - 1.0, 1.0 - p.y / u.a.y * 2.0, 0.0, 1.0);
    o.world = world;
    o.extra = i.rect;
    o.local = corner * box.zw;
    o.size = box.zw;
    o.clip = (u.a.zwzw + i.clip * zoom) * u.b.x;
    o.color = unpack_unorm4x8_to_float(i.color) * u.c.z;
    o.border_color = unpack_unorm4x8_to_float(i.border_color) * u.c.z;
    o.radii = i.data;
    o.border = i.border;
    o.kind = i.kind;
    o.scale = u.b.x * zoom;
    float2 atlas_size = i.kind == 8 ? float2(u.c.x) : u.b.yz;
    o.uv = (i.data.xy + corner * i.data.zw) / atlas_size;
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

float gaussian(float x, float sigma) {
    return exp(-(x * x) / (2.0 * sigma * sigma)) / (sqrt(2.0 * M_PI_F) * sigma);
}

// The error function, as a fast approximation (Abramowitz and Stegun style).
float2 erf2(float2 x) {
    float2 s = sign(x), a = abs(x);
    x = 1.0 + (0.278393 + (0.230389 + 0.078108 * (a * a)) * a) * a;
    x *= x;
    return s - s / (x * x);
}

// Blur along x of a rounded box with half size `half_size` and corner `corner`, at row y.
float blur_along_x(float x, float y, float sigma, float corner, float2 half_size) {
    float delta = min(half_size.y - corner - abs(y), 0.0);
    float curved = half_size.x - corner + sqrt(max(0.0, corner * corner - delta * delta));
    float2 integral = 0.5 + 0.5 * erf2((x + float2(-curved, curved)) * (sqrt(0.5) / sigma));
    return integral.y - integral.x;
}

// p: position relative to the shape's centre, logical pixels.
float shadow_alpha(float2 p, float2 half_size, float corner, float sigma) {
    float low = p.y - half_size.y;
    float high = p.y + half_size.y;
    float start = clamp(-3.0 * sigma, low, high);
    float end = clamp(3.0 * sigma, low, high);
    float step = (end - start) / 4.0;
    float y = start + step * 0.5;
    float value = 0.0;
    for (int i = 0; i < 4; i++) {
        value += blur_along_x(p.x, p.y - y, sigma, corner, half_size) * gaussian(y, sigma) * step;
        y += step;
    }
    return value;
}

fragment float4 fs(VOut in [[stage_in]], texture2d<float> atlas [[texture(0)]], texture2d<float> picture [[texture(1)]],
                   texture2d<float> emoji [[texture(2)]]) {
    if (any(in.pos.xy < in.clip.xy) || any(in.pos.xy >= in.clip.zw)) {
        discard_fragment();
    }
    if (in.kind == 1) {
        // Linear, so that text a transform scales stays smooth. At zoom 1 it reads whole texels.
        constexpr sampler s(filter::linear, address::clamp_to_edge);
        return in.color * atlas.sample(s, in.uv).r;
    }
    if (in.kind == 8) {
        // An emoji: its premultiplied colours, faded by the alpha of the text colour and the opacity.
        constexpr sampler s(filter::linear, address::clamp_to_edge);
        return emoji.sample(s, in.uv) * in.color.a;
    }
    if (in.kind == 7) {
        // The image fills the box, cut to the rounded corner. `radii` holds the UV rectangle shown.
        constexpr sampler s(filter::linear, address::clamp_to_edge);
        float2 half_size = in.size * 0.5;
        float d = rounded_box(in.local - half_size, half_size, in.border) * in.scale;
        float coverage = clamp(0.5 - d, 0.0, 1.0);
        if (coverage <= 0.0) {
            discard_fragment();
        }
        float2 uv = mix(in.radii.xy, in.radii.zw, in.local / in.size);
        return picture.sample(s, uv) * (coverage * in.color.a);
    }
    if (in.kind == 6) {
        // The gradient line is as long as CSS's: it runs through the centre along dir.
        float2 half_gradient = in.size * 0.5;
        float2 q = in.local - half_gradient;
        float a = in.border;
        float2 dir = float2(sin(a), -cos(a));
        float len = abs(in.size.x * sin(a)) + abs(in.size.y * cos(a));
        float t = clamp(dot(q, dir) / max(len, 1e-4) + 0.5, 0.0, 1.0);
        float r = corner_radius(q, in.radii);
        float d = rounded_box(q, half_gradient, r) * in.scale;
        float coverage = clamp(0.5 - d, 0.0, 1.0);
        if (coverage <= 0.0) {
            discard_fragment();
        }
        return mix(in.color, in.border_color, t) * coverage;
    }
    if (in.kind >= 3) {
        // d: distance outside the shape in device pixels.
        float d;
        if (in.kind == 3) {
            float2 a = in.extra.xy;
            float2 ba = in.extra.zw - a;
            float2 pa = in.world - a;
            float h = clamp(dot(pa, ba) / max(dot(ba, ba), 1e-6), 0.0, 1.0);
            d = (length(pa - ba * h) - in.radii.x) * in.scale;
        } else if (in.kind == 4) {
            float2 p[4] = { in.extra.xy, in.extra.zw, in.radii.xy, in.radii.zw };
            float area = 0.0;
            for (int k = 0; k < 4; k++) {
                float2 a = p[k], b = p[(k + 1) % 4];
                area += a.x * b.y - a.y * b.x;
            }
            float side = area >= 0.0 ? 1.0 : -1.0;
            d = -1e9;
            for (int k = 0; k < 4; k++) {
                float2 e = p[(k + 1) % 4] - p[k];
                float len = length(e);
                if (len < 1e-5) {
                    continue;
                }
                float2 q = in.world - p[k];
                float out_dist = -side * (e.x * q.y - e.y * q.x) / len * in.scale;
                // Vertical edges are cut hard so that neighbours share them without a seam.
                if (abs(e.x) < 1e-4) {
                    out_dist = out_dist > 0.0 ? 1e9 : -1e9;
                }
                d = max(d, out_dist);
            }
        } else {
            float2 q = in.world - in.extra.xy;
            float len = length(q);
            float ring = (abs(len - in.extra.z) - in.extra.w) * in.scale;
            float t = atan2(q.x, -q.y) - in.radii.x;
            t -= 2.0 * M_PI_F * floor(t / (2.0 * M_PI_F));
            float sweep = in.radii.y;
            float edge = t <= sweep ? -min(t, sweep - t) : min(t - sweep, 2.0 * M_PI_F - t);
            d = max(ring, edge * len * in.scale);
        }
        float coverage = clamp(0.5 - d, 0.0, 1.0);
        if (coverage <= 0.0) {
            discard_fragment();
        }
        return in.color * coverage;
    }
    float2 half_size = in.size * 0.5;
    float2 p = in.local - half_size;
    if (in.kind == 2) {
        // The box is the instance less its 1.5 sigma padding; sigma is half the blur radius.
        float2 half_shape = half_size - 1.5 * in.border;
        float sigma = max(in.border * 0.5, 0.5 / in.scale);
        float corner = min(corner_radius(p, in.radii), min(half_shape.x, half_shape.y));
        return in.color * shadow_alpha(p, half_shape, corner, sigma);
    }
    float r = corner_radius(p, in.radii);
    float d = rounded_box(p, half_size, r) * in.scale;
    if (in.border <= 0.0 && d <= -0.6) {
        // Well inside: the coverage is 1. The margin past -0.5 keeps rounding from putting it below 1.
        return in.color;
    }
    float coverage = clamp(0.5 - d, 0.0, 1.0);
    if (coverage <= 0.0) {
        discard_fragment();
    }
    float4 color = in.color;
    if (in.border > 0.0) {
        float inner_r = max(r - in.border, 0.0);
        float di = rounded_box(p, half_size - in.border, inner_r) * in.scale;
        if (d <= -0.6 && di <= -0.6) {
            // Well inside the inner edge: the border adds nothing. The fill,
            // and with no fill nothing to blend at all.
            if (all(in.color == float4(0.0))) {
                discard_fragment();
            }
            return in.color;
        }
        float in_border = clamp(0.5 + di, 0.0, 1.0);
        color = mix(in.color, in.border_color, in_border);
    }
    return color * coverage;
}
