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
// c: colour atlas width and height, which is square, the opacity the colours of the call are multiplied by,
//    and the number of instances drawn before the call, or -1 past the numbers a float holds (see `depth_of`).
// cut: the cut of a turned call, in layer coordinates, as its corners.
// turn: the cosine and sine of the call's angle, then 1 for a turned call.
struct Uniforms {
    float4 a;
    float4 b;
    float4 c;
    float4 cut;
    float4 turn;
};

// The kinds of instance a pipeline draws, one bit for each `KIND_*`. A draw
// call runs a pipeline whose kinds hold all of its instances' kinds; the
// code for the other kinds is left out of its shader, which makes it faster.
constant uint kinds [[function_constant(0)]];

bool has(uint kind) {
    return ((kinds >> kind) & 1u) != 0u;
}

struct VOut {
    float4 pos [[position]];
    float2 local;
    float2 size [[flat]];
    float4 clip [[flat]];
    uint color [[flat]];
    uint border_color [[flat]];
    float4 radii [[flat]];
    float4 extra [[flat]];
    float2 world;
    float border [[flat]];
    uint kind [[flat]];
    float2 uv;
};

// The depth of an instance: its own number in the frame, over 2^24, so that a
// later instance is nearer. Past the numbers a float holds, the nearest of all.
float depth_of(uint iid, constant Uniforms& u) {
    return u.c.w >= 0.0 ? (u.c.w + float(iid) + 1.0) / 16777216.0 : 1.0;
}

// How far inside a quad's edges the border and the corners end, and one more
// device pixel: past it every pixel has the fill's colour, whole.
float middle_inset(Instance i, float px) {
    float rmax = max(max(i.data.x, i.data.y), max(i.data.z, i.data.w));
    return max(rmax, i.border) + px;
}

// A point in layer coordinates, in device pixels.
float2 device_position(float2 world, constant Uniforms& u) {
    if (u.turn.z > 0.0) {
        world = float2(world.x * u.turn.x - world.y * u.turn.y, world.x * u.turn.y + world.y * u.turn.x);
    }
    return (u.a.zw + world * u.b.w) * u.b.x;
}

struct SolidOut {
    float4 pos [[position]];
    float4 color [[flat]];
};

// The solid pass: the middle of each quad with an opaque fill, at its depth
// and with no blending, before the colour pass. The GPU shades only the
// nearest of them, with a shader that returns a colour. In the colour pass the
// depth test then rejects the quad's own pixels there, and those of every
// instance under it, before their shader runs. Cut to the instance's clip, as
// the colour pass cuts each pixel. Other instances cover nothing, and so does
// every instance of a turned call, whose edges and cuts do not lie along the pixels.
vertex SolidOut vs_solid(uint vid [[vertex_id]], uint iid [[instance_id]],
                         const device Instance* instances [[buffer(0)]],
                         constant Uniforms& u [[buffer(1)]]) {
    Instance i = instances[iid];
    float2 corner = float2(float(vid & 1), float(vid >> 1));
    float scale = u.b.x * u.b.w;
    float inset = middle_inset(i, 1.0 / scale);
    float2 lo = (u.a.zw + (i.rect.xy + inset) * u.b.w) * u.b.x;
    float2 hi = (u.a.zw + (i.rect.xy + i.rect.zw - inset) * u.b.w) * u.b.x;
    float4 clip = (u.a.zwzw + i.clip * u.b.w) * u.b.x;
    lo = max(lo, clip.xy);
    hi = min(hi, clip.zw);
    bool solid = i.kind == 0 && (i.color >> 24) == 255u && u.c.z == 1.0 && u.c.w >= 0.0 && u.turn.z == 0.0;
    if (!solid || any(hi <= lo)) {
        hi = lo;
    }
    float2 p = mix(lo, hi, corner);
    SolidOut o;
    o.pos = float4(p.x / u.a.x * 2.0 - 1.0, 1.0 - p.y / u.a.y * 2.0, depth_of(iid, u), 1.0);
    o.color = unpack_unorm4x8_to_float(i.color);
    return o;
}

fragment float4 fs_solid(SolidOut in [[stage_in]]) {
    return in.color;
}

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
    if (i.kind == 0 && i.color == 0 && (i.border <= 0.0 || i.border_color == 0)) {
        // A box that shows nothing, such as the place of a hover fill: no pixel to shade.
        box.zw = float2(0.0);
    }
    float2 local = corner * box.zw;
    bool is_turned = u.turn.z > 0.0;
    if (is_turned) {
        // The edges do not lie along the pixels, so the smoothed half of one is
        // outside the box: half a texel of a mask, whose padding is empty, or a pixel of a shape.
        float2 pad = float2(px);
        if (i.kind == 1 || i.kind == 8) {
            pad = 0.5 * box.zw / max(i.data.zw, float2(1.0));
        } else if (i.kind >= 2 && i.kind <= 5) {
            pad = float2(0.0);
        }
        pad = all(box.zw > 0.0) ? pad : float2(0.0);
        local = corner * (box.zw + 2.0 * pad) - pad;
    }
    float2 world = box.xy + local;
    float2 p = device_position(world, u);
    VOut o;
    o.pos = float4(p.x / u.a.x * 2.0 - 1.0, 1.0 - p.y / u.a.y * 2.0, depth_of(iid, u), 1.0);
    o.world = world;
    o.extra = i.rect;
    o.local = local;
    o.size = box.zw;
    o.clip = (u.a.zwzw + i.clip * zoom) * u.b.x;
    o.color = i.color;
    o.border_color = i.border_color;
    o.radii = i.data;
    o.border = i.border;
    // Bit 8 of the kind: the clip cuts the box. A clip a device pixel or more
    // outside it on every side cuts no pixel the box covers, so the shader
    // does not read it.
    float4 device_box = (u.a.zwzw + float4(box.xy, box.xy + box.zw) * zoom) * u.b.x;
    bool cut = any(o.clip.xy > device_box.xy - 1.0) || any(o.clip.zw < device_box.zw + 1.0);
    o.kind = i.kind | (cut ? 256u : 0u);
    float2 atlas_size = i.kind == 8 ? float2(u.c.x) : u.b.yz;
    o.uv = (i.data.xy + corner * i.data.zw) / atlas_size;
    if (is_turned) {
        // Bit 9 of the kind: the clip cuts the box of a turned call. It is in
        // layer coordinates and has a smoothed edge.
        o.clip = float4(max(i.clip.xy, u.cut.xy), min(i.clip.zw, u.cut.zw));
        bool cuts = any(o.clip.xy > box.xy - 2.0 * px) || any(o.clip.zw < box.xy + box.zw + 2.0 * px);
        o.kind = i.kind | (cuts ? 512u : 0u);
        o.uv = (i.data.xy + local / max(box.zw, float2(1e-6)) * i.data.zw) / atlas_size;
    }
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

// A shadow inside the box: what the box has outside its hole, which is the box
// moved by the offset (radii.xy) and shrunk by the spread (radii.z), blurred by radii.w.
// Each corner is a share of the largest, `border`, packed in `border_color`.
// How much of the shadow's colour the pixel has.
static inline float inset_shadow(VOut in, float scale) {
    float4 corners = unpack_unorm4x8_to_float(in.border_color) * in.border;
    float2 half_size = in.size * 0.5;
    float2 p = in.local - half_size;
    float inside = clamp(0.5 - rounded_box(p, half_size, corner_radius(p, corners)) * scale, 0.0, 1.0);
    float2 half_hole = half_size - in.radii.z;
    float least = min(half_hole.x, half_hole.y);
    if (least <= 0.0) {
        return inside;
    }
    float2 q = p - in.radii.xy;
    // A square corner stays square, also when a negative spread grows the hole.
    float r = corner_radius(q, corners);
    float corner = r > 0.0 ? clamp(r - in.radii.z, 0.0, least) : 0.0;
    if (in.radii.w <= 0.0) {
        // The part of the box's own coverage that the hole leaves, so an edge they share shows nothing.
        float hole = clamp(0.5 - rounded_box(q, half_hole, corner) * scale, 0.0, 1.0);
        return inside - min(inside, hole);
    }
    float sigma = max(in.radii.w * 0.5, 0.5 / scale);
    return inside * (1.0 - clamp(shadow_alpha(q, half_hole, corner, sigma), 0.0, 1.0));
}

// A colour of an instance, premultiplied RGBA8, as floats faded by the call's opacity.
float4 faded(uint colour, constant Uniforms& u) {
    return unpack_unorm4x8_to_float(colour) * u.c.z;
}

// The colour of a pixel of an instance.
static inline float4 shade(VOut in, texture2d<float> atlas, texture2d<float> picture, texture2d<float> emoji,
                           constant Uniforms& u) {
    // The colour, faded, and device pixels per logical pixel: made here from
    // the packed colour and the uniforms, as each value the vertex passes
    // costs every pixel.
    float4 in_color = faded(in.color, u);
    float in_scale = u.b.x * u.b.w;
    uint kind = in.kind & 255u;
    if ((in.kind & 256u) != 0u && (any(in.pos.xy < in.clip.xy) || any(in.pos.xy >= in.clip.zw))) {
        discard_fragment();
    }
    if (has(1) && kind == 1) {
        // Linear, so that text a transform scales stays smooth. At zoom 1 it reads whole texels.
        constexpr sampler s(filter::linear, address::clamp_to_edge);
        return in_color * atlas.sample(s, in.uv).r;
    }
    if (has(8) && kind == 8) {
        // An emoji: its premultiplied colours, faded by the alpha of the text colour and the opacity.
        constexpr sampler s(filter::linear, address::clamp_to_edge);
        return emoji.sample(s, in.uv) * in_color.a;
    }
    if (has(7) && kind == 7) {
        // The image fills the box, cut to the rounded corner. `radii` holds the UV rectangle shown.
        constexpr sampler s(filter::linear, address::clamp_to_edge);
        float2 half_size = in.size * 0.5;
        float d = rounded_box(in.local - half_size, half_size, in.border) * in_scale;
        float coverage = clamp(0.5 - d, 0.0, 1.0);
        if (coverage <= 0.0) {
            discard_fragment();
        }
        float2 uv = mix(in.radii.xy, in.radii.zw, in.local / in.size);
        return picture.sample(s, uv) * (coverage * in_color.a);
    }
    if (has(6) && kind == 6) {
        // The gradient line is as long as CSS's: it runs through the centre along dir.
        float2 half_gradient = in.size * 0.5;
        float2 q = in.local - half_gradient;
        float a = in.border;
        float2 dir = float2(sin(a), -cos(a));
        float len = abs(in.size.x * sin(a)) + abs(in.size.y * cos(a));
        float t = clamp(dot(q, dir) / max(len, 1e-4) + 0.5, 0.0, 1.0);
        float r = corner_radius(q, in.radii);
        float d = rounded_box(q, half_gradient, r) * in_scale;
        float coverage = clamp(0.5 - d, 0.0, 1.0);
        if (coverage <= 0.0) {
            discard_fragment();
        }
        return mix(in_color, faded(in.border_color, u), t) * coverage;
    }
    if (has(9) && kind == 9) {
        float coverage = inset_shadow(in, in_scale);
        if (coverage <= 0.0) {
            discard_fragment();
        }
        return in_color * coverage;
    }
    if ((has(3) || has(4) || has(5)) && kind >= 3) {
        // d: distance outside the shape in device pixels.
        float d;
        if (kind == 3) {
            float2 a = in.extra.xy;
            float2 ba = in.extra.zw - a;
            float2 pa = in.world - a;
            float h = clamp(dot(pa, ba) / max(dot(ba, ba), 1e-6), 0.0, 1.0);
            d = (length(pa - ba * h) - in.radii.x) * in_scale;
        } else if (kind == 4) {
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
                float out_dist = -side * (e.x * q.y - e.y * q.x) / len * in_scale;
                // Vertical edges are cut hard so that neighbours share them without a seam.
                if (abs(e.x) < 1e-4) {
                    out_dist = out_dist > 0.0 ? 1e9 : -1e9;
                }
                d = max(d, out_dist);
            }
        } else {
            float2 q = in.world - in.extra.xy;
            float len = length(q);
            float ring = (abs(len - in.extra.z) - in.extra.w) * in_scale;
            float t = atan2(q.x, -q.y) - in.radii.x;
            t -= 2.0 * M_PI_F * floor(t / (2.0 * M_PI_F));
            float sweep = in.radii.y;
            float edge = t <= sweep ? -min(t, sweep - t) : min(t - sweep, 2.0 * M_PI_F - t);
            d = max(ring, edge * len * in_scale);
        }
        float coverage = clamp(0.5 - d, 0.0, 1.0);
        if (coverage <= 0.0) {
            discard_fragment();
        }
        return in_color * coverage;
    }
    float2 half_size = in.size * 0.5;
    float2 p = in.local - half_size;
    if (has(2) && kind == 2) {
        // The box is the instance less its 1.5 sigma padding; sigma is half the blur radius.
        float2 half_shape = half_size - 1.5 * in.border;
        float sigma = max(in.border * 0.5, 0.5 / in_scale);
        float corner = min(corner_radius(p, in.radii), min(half_shape.x, half_shape.y));
        return in_color * shadow_alpha(p, half_shape, corner, sigma);
    }
    float r = corner_radius(p, in.radii);
    float d = rounded_box(p, half_size, r) * in_scale;
    if (in.border <= 0.0 && d <= -0.6) {
        // Well inside: the coverage is 1. The margin past -0.5 keeps rounding from putting it below 1.
        return in_color;
    }
    float coverage = clamp(0.5 - d, 0.0, 1.0);
    if (coverage <= 0.0) {
        discard_fragment();
    }
    float4 color = in_color;
    if (in.border > 0.0) {
        float inner_r = max(r - in.border, 0.0);
        float di = rounded_box(p, half_size - in.border, inner_r) * in_scale;
        if (d <= -0.6 && di <= -0.6) {
            // Well inside the inner edge: the border adds nothing. The fill,
            // and with no fill nothing to blend at all.
            if (all(in_color == float4(0.0))) {
                discard_fragment();
            }
            return in_color;
        }
        float in_border = clamp(0.5 + di, 0.0, 1.0);
        color = mix(in_color, faded(in.border_color, u), in_border);
    }
    return color * coverage;
}

// How much of the pixel the clip of a turned call leaves. On each axis that is no
// more than the clip is wide, as the two smoothed edges of a thin one would leave half.
static inline float cut_coverage(VOut in, constant Uniforms& u) {
    if ((in.kind & 512u) == 0u) {
        return 1.0;
    }
    float scale = u.b.x * u.b.w;
    float2 inside = min(in.world - in.clip.xy, in.clip.zw - in.world) * scale;
    float2 on_axis = min(clamp(0.5 + inside, 0.0, 1.0), max((in.clip.zw - in.clip.xy) * scale, 0.0));
    float left = on_axis.x * on_axis.y;
    if (left <= 0.0) {
        discard_fragment();
    }
    return left;
}

fragment float4 fs(VOut in [[stage_in]], texture2d<float> atlas [[texture(0)]], texture2d<float> picture [[texture(1)]],
                   texture2d<float> emoji [[texture(2)]], constant Uniforms& u [[buffer(1)]]) {
    return shade(in, atlas, picture, emoji, u) * cut_coverage(in, u);
}

// The same, for a pass with a depth target: the depth test runs before the
// shader, so a pixel under a solid middle is never shaded. A
// pass without one runs `fs`, which is faster there.
[[early_fragment_tests]] fragment float4 fs_depth(VOut in [[stage_in]], texture2d<float> atlas [[texture(0)]],
                                                  texture2d<float> picture [[texture(1)]],
                                                  texture2d<float> emoji [[texture(2)]],
                                                  constant Uniforms& u [[buffer(1)]]) {
    return shade(in, atlas, picture, emoji, u) * cut_coverage(in, u);
}
