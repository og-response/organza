#include <metal_stdlib>
using namespace metal;

// No product is folded into a sum. Each pipeline is compiled on its own, and
// would fold others, so that a pixel halfway between two colours could change
// with the pipeline that draws it.
#pragma METAL fp contract(off)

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
//    The call of a blurred picture has the device pixel at its corner in place of the atlas, and in c.x
//    how many of its pixels one of the target is wide.
// c: colour atlas width and height, which is square, the opacity the colours of the call are multiplied by,
//    and the depth number of the call, past those of every call before it (see `depth_of`).
// cut: the cut of a turned call, in layer coordinates, as its corners.
// turn: where a step along the x axis of a turned call's layer goes, 1 for a turned call, and 1 for a call of the solid pass.
// warp: for a call that stands in depth: what a step along each axis adds to the distance
//    from the eye, the distance of the layer's origin, and 1. Else 0, 0, 1 and 0.
// across: where a step along the y axis of a turned call's layer goes.
struct Uniforms {
    float4 a;
    float4 b;
    float4 c;
    float4 cut;
    float4 turn;
    float4 warp;
    float4 across;
};

// The kinds of instance a pipeline draws, one bit for each `KIND_*`. A draw
// call runs a pipeline whose kinds hold all of its instances' kinds; the
// code for the other kinds is left out of its shader, which makes it faster.
constant uint kinds [[function_constant(0)]];

// The bit for calls that are turned, past every `KIND_*`.
constant uint TURNED = 29;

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

// The depth of an instance, over the largest number a depth of 16 bits holds:
// nearer than every opaque box before it. In a call of the solid pass each
// instance has its own number. No other call writes a depth, so there one
// number serves all its instances.
float depth_of(uint iid, constant Uniforms& u) {
    return (u.c.w + (u.turn.w > 0.0 ? float(iid) : 0.0) + 1.0) / 65535.0;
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
        world = world.x * u.turn.xy + world.y * u.across.xy;
    }
    return (u.a.zw + world * u.b.w) * u.b.x;
}

// How far the point `world` of a layer in depth is from the eye, and never 0.
float distance_at(float2 world, constant Uniforms& u) {
    float away = world.x * u.warp.x + world.y * u.warp.y + u.warp.z;
    return abs(away) < 1e-5 ? 1e-5 : away;
}

// How far a device pixel reaches at the point `world` of a layer in depth, along the layer's
// x axis across an upright edge and along its y axis across a level one. A layer seen from its
// side has no such length, so it ends somewhere.
float2 pixel_at(float2 world, constant Uniforms& u) {
    float away = max(distance_at(world, u), 1e-3);
    float2 at = (u.a.zw + world.x * u.turn.xy + world.y * u.across.xy) / away;
    float2 along_x = (u.turn.xy - at * u.warp.x) / away;
    float2 along_y = (u.across.xy - at * u.warp.y) / away;
    float area = max(abs(along_x.x * along_y.y - along_x.y * along_y.x), 1e-6);
    return min(float2(length(along_y), length(along_x)) / (area * u.b.x), float2(64.0));
}

// The colour of an instance of the solid pass is the whole colour.
bool opaque(Instance i) {
    return i.kind == 0 && (i.color >> 24) == 255u;
}

// Whether the solid pass draws all of an opaque box, and not only its middle:
// no border, no round corner, and edges along the pixels after the clip cut
// it. `box` is then what it covers in device pixels, as its corners.
bool whole(Instance i, constant Uniforms& u, thread float4& box) {
    float4 cut = (u.a.zwzw + float4(i.rect.xy, i.rect.xy + i.rect.zw) * u.b.w) * u.b.x;
    float4 clip = (u.a.zwzw + i.clip * u.b.w) * u.b.x;
    cut = float4(max(cut.xy, clip.xy), min(cut.zw, clip.zw));
    box = round(cut);
    // An edge this near a pixel's changes no colour of 8 bits.
    return i.border <= 0.0 && all(i.data <= 0.0) && all(abs(cut - box) < 1.0 / 1024.0);
}

struct SolidOut {
    float4 pos [[position]];
    float4 color [[flat]];
};

// The solid pass: the middle of each quad with an opaque fill, at its depth
// and with no blending, before the colour pass. The GPU shades only the
// nearest of them, with a shader that returns a colour. In the colour pass the
// depth test then rejects the quad's own pixels there, and those of every
// instance under it, before their shader runs. A box that is `whole` is drawn
// here to its edges, and the colour pass leaves it out. Cut to the instance's
// clip, as the colour pass cuts it. Other instances cover nothing. A turned or
// faded call is not in the pass.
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
    float4 all_of_it;
    if (whole(i, u, all_of_it)) {
        lo = all_of_it.xy;
        hi = all_of_it.zw;
    }
    if (!opaque(i) || any(hi <= lo)) {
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

// The box around the part of a ring that an arc covers, from the ring's centre,
// as its corners: around both ends of the arc and each axis it crosses. The
// rest of the ring's own box has no pixel to shade.
float4 arc_box(Instance i, float px) {
    float inner = max(i.rect.z - i.rect.w, 0.0);
    float outer = i.rect.z + i.rect.w;
    float start = i.data.x, sweep = i.data.y;
    float2 lo = float2(outer), hi = float2(-outer);
    for (int k = 0; k < 2; k++) {
        float at = start + float(k) * sweep;
        float2 dir = float2(sin(at), -cos(at));
        lo = min(lo, min(dir * inner, dir * outer));
        hi = max(hi, max(dir * inner, dir * outer));
    }
    const float2 axes[4] = { float2(0.0, -1.0), float2(1.0, 0.0), float2(0.0, 1.0), float2(-1.0, 0.0) };
    for (int k = 0; k < 4; k++) {
        float turn = float(k) * M_PI_2_F - start;
        turn -= 2.0 * M_PI_F * floor(turn / (2.0 * M_PI_F));
        if (turn <= sweep) {
            lo = min(lo, axes[k] * outer);
            hi = max(hi, axes[k] * outer);
        }
    }
    // The smoothed edge, and a pixel for what the sines round off.
    return float4(max(lo - 2.0 * px, -(outer + px)), min(hi + 2.0 * px, outer + px));
}

vertex VOut vs(uint vid [[vertex_id]], uint iid [[instance_id]],
               const device Instance* instances [[buffer(0)]],
               constant Uniforms& u [[buffer(1)]]) {
    Instance i = instances[iid];
    float2 corner = float2(float(vid & 1), float(vid >> 1));
    // The box the instance covers, in layer coordinates. Strokes, polygons
    // and arcs cover their bounds and more for the smoothed edge.
    float4 box = i.rect;
    float zoom = u.b.w;
    float px = 1.0 / (u.b.x * zoom);
    float2 reach = float2(px);
    bool deep = u.warp.w > 0.0;
    if (deep) {
        // How far a device pixel reaches in the layer, across the box and down it, here at this corner.
        float2 at = i.rect.xy + corner * i.rect.zw;
        if (i.kind == 3 || i.kind == 4) {
            at = mix(i.rect.xy, i.rect.zw, corner);
        } else if (i.kind == 5) {
            at = i.rect.xy + (2.0 * corner - 1.0) * (i.rect.z + i.rect.w);
        }
        reach = pixel_at(at, u);
        px = max(reach.x, reach.y);
    }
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
        float4 part = arc_box(i, px);
        box = float4(i.rect.xy + part.xy, part.zw - part.xy);
    }
    if (i.kind == 0 && i.color == 0 && (i.border <= 0.0 || i.border_color == 0)) {
        // A box that shows nothing, such as the place of a hover fill: no pixel to shade.
        box.zw = float2(0.0);
    }
    float4 drawn;
    if (u.turn.w > 0.0 && opaque(i) && whole(i, u, drawn)) {
        // The solid pass drew it.
        box.zw = float2(0.0);
    }
    float2 local = corner * box.zw;
    bool is_turned = u.turn.z > 0.0;
    if (is_turned) {
        // The edges do not lie along the pixels, so the smoothed half of one is
        // outside the box: half a texel of a mask, whose padding is empty, or a pixel of a shape.
        float2 pad = reach;
        if (i.kind == 1 || i.kind == 8 || i.kind == 10) {
            pad = 0.5 * box.zw / max(i.data.zw, float2(1.0));
        } else if (i.kind >= 2 && i.kind <= 5) {
            pad = float2(0.0);
        }
        pad = all(box.zw > 0.0) ? pad : float2(0.0);
        local = corner * (box.zw + 2.0 * pad) - pad;
    }
    float2 world = box.xy + local;
    float2 p = device_position(world, u);
    float away = 1.0;
    if (deep) {
        away = distance_at(world, u);
        p /= away;
    }
    VOut o;
    o.pos = float4(p.x / u.a.x * 2.0 - 1.0, 1.0 - p.y / u.a.y * 2.0, depth_of(iid, u), 1.0);
    if (deep) {
        // The place and the distance from the eye, so that all between the corners is seen in depth too.
        o.pos *= away;
    }
    o.world = world;
    o.extra = i.rect;
    o.local = local;
    o.size = box.zw;
    o.clip = float4(0.0);
    o.color = i.color;
    o.border_color = i.border_color;
    o.radii = i.data;
    o.border = i.border;
    o.kind = i.kind;
    float2 atlas_size = i.kind == 8 ? float2(u.c.x) : u.b.yz;
    o.uv = (i.data.xy + corner * i.data.zw) / atlas_size;
    if (is_turned) {
        // Bit 8 of the kind: the clip cuts the box of a turned call. It is in
        // layer coordinates and has a smoothed edge.
        o.clip = float4(max(i.clip.xy, u.cut.xy), min(i.clip.zw, u.cut.zw));
        bool cuts = any(o.clip.xy > box.xy - 2.0 * px) || any(o.clip.zw < box.xy + box.zw + 2.0 * px);
        // Bit 9: the call stands in depth.
        o.kind = i.kind | (cuts ? 256u : 0u) | (deep ? 512u : 0u);
        o.uv = (i.data.xy + local / max(box.zw, float2(1e-6)) * i.data.zw) / atlas_size;
        return o;
    }
    float4 device_box = (u.a.zwzw + float4(box.xy, box.xy + box.zw) * zoom) * u.b.x;
    float4 clip = (u.a.zwzw + i.clip * zoom) * u.b.x;
    if (any(clip.xy > device_box.xy) || any(clip.zw < device_box.zw)) {
        // The clip cuts the box here, so that no pixel has to: to the pixels with
        // their centre inside it.
        float2 lo = max(device_box.xy, ceil(clip.xy - 0.5));
        float2 hi = max(lo, min(device_box.zw, ceil(clip.zw - 0.5)));
        p = mix(lo, hi, corner);
        o.pos.xy = float2(p.x / u.a.x * 2.0 - 1.0, 1.0 - p.y / u.a.y * 2.0);
        o.local = (p / u.b.x - u.a.zw) / zoom - box.xy;
        o.world = box.xy + o.local;
        o.uv = (i.data.xy + o.local / max(box.zw, float2(1e-6)) * i.data.zw) / atlas_size;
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

// The colour of a gradient at `q` from the centre of its box.
// The gradient line is as long as CSS's: it runs through the centre along dir.
static inline float4 gradient_color(VOut in, float2 q, float4 in_color, constant Uniforms& u) {
    float a = in.border;
    float2 dir = float2(sin(a), -cos(a));
    float len = abs(in.size.x * sin(a)) + abs(in.size.y * cos(a));
    float t = clamp(dot(q, dir) / max(len, 1e-4) + 0.5, 0.0, 1.0);
    return mix(in_color, faded(in.border_color, u), t);
}

// How much of the pixel at `q` from the centre a box with rounded corners covers.
static inline float box_coverage(VOut in, float2 q, float scale) {
    float d = rounded_box(q, in.size * 0.5, corner_radius(q, in.radii)) * scale;
    return clamp(0.5 - d, 0.0, 1.0);
}

// The colour of a pixel of an instance. A pixel the instance does not cover is
// clear, which blending leaves as it is. The shader never discards one: that
// alone makes every pixel slower on Apple's GPUs.
static inline float4 shade(VOut in, texture2d<float> atlas, texture2d<float> picture, texture2d<float> emoji,
                           float in_scale, constant Uniforms& u) {
    // The colour, faded: made here from the packed colour and the uniforms, as each
    // value the vertex passes costs every pixel. `in_scale` is device pixels per
    // logical pixel.
    float4 in_color = faded(in.color, u);
    uint kind = in.kind & 255u;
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
        // The image fills the box, cut to the rounded corner, or has a round hole in its middle.
        // `radii` holds the UV rectangle shown.
        constexpr sampler s(filter::linear, address::clamp_to_edge);
        float2 half_size = in.size * 0.5;
        float2 q = in.local - half_size;
        float d = (in.border < 0.0 ? -in.border - length(q) : rounded_box(q, half_size, in.border)) * in_scale;
        float coverage = clamp(0.5 - d, 0.0, 1.0);
        float2 uv = mix(in.radii.xy, in.radii.zw, in.local / in.size);
        return picture.sample(s, uv) * (coverage * in_color.a);
    }
    if (has(6) && kind == 6) {
        float2 q = in.local - in.size * 0.5;
        return gradient_color(in, q, in_color, u) * box_coverage(in, q, in_scale);
    }
    if (has(10) && kind == 10) {
        // A letter whose colour is that of a gradient over its box.
        constexpr sampler s(filter::linear, address::clamp_to_edge);
        return gradient_color(in, in.local - in.size * 0.5, in_color, u) * atlas.sample(s, in.uv).r;
    }
    if (has(11) && kind == 11) {
        // What is behind the box, blurred.
        constexpr sampler s(filter::linear, address::clamp_to_edge);
        float coverage = box_coverage(in, in.local - in.size * 0.5, in_scale);
        float2 whole = float2(picture.get_width(), picture.get_height());
        // By the place on the screen: what is behind lies flat there, however the box is turned.
        return picture.sample(s, (in.pos.xy - u.b.yz) * u.c.x / whole) * (coverage * in_color.a);
    }
    if (has(9) && kind == 9) {
        float coverage = inset_shadow(in, in_scale);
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
            if (ring >= 0.5) {
                // Off the ring, whatever the angle, which costs the most.
                return float4(0.0);
            }
            float t = atan2(q.x, -q.y) - in.radii.x;
            t -= 2.0 * M_PI_F * floor(t / (2.0 * M_PI_F));
            float sweep = in.radii.y;
            float edge = t <= sweep ? -min(t, sweep - t) : min(t - sweep, 2.0 * M_PI_F - t);
            d = max(ring, edge * len * in_scale);
        }
        float coverage = clamp(0.5 - d, 0.0, 1.0);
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
    float4 color = in_color;
    if (in.border > 0.0) {
        float inner_r = max(r - in.border, 0.0);
        float di = rounded_box(p, half_size - in.border, inner_r) * in_scale;
        if (d <= -0.6 && di <= -0.6) {
            // Well inside the inner edge: the border adds nothing.
            return in_color;
        }
        float in_border = clamp(0.5 + di, 0.0, 1.0);
        color = mix(in_color, faded(in.border_color, u), in_border);
    }
    return color * coverage;
}

// How many device pixels one pixel of a layer in depth is, across the edge nearest to `in`. A step to
// the next pixel to the right is `right` in the layer, and one down is `down`.
static inline float pixels_across(VOut in, float2 right, float2 down) {
    uint kind = in.kind & 255u;
    if (kind >= 3 && kind <= 5) {
        // The edge of a line, a quadrilateral or an arc may run any way, so this is the mean.
        return 1.0 / sqrt(max(abs(right.x * down.y - right.y * down.x), 1e-9));
    }
    float2 half_size = in.size * 0.5;
    float2 p = in.local - half_size;
    float r = corner_radius(p, in.radii);
    if (kind == 7) {
        r = in.border;
    } else if (kind == 9) {
        r = corner_radius(p, unpack_unorm4x8_to_float(in.border_color) * in.border);
    }
    float2 q = abs(p) - half_size + r;
    float2 across = q.x > q.y ? float2(1.0, 0.0) : float2(0.0, 1.0);
    if (q.x > 0.0 && q.y > 0.0) {
        across = q / max(length(q), 1e-6);
    }
    across *= select(float2(-1.0), float2(1.0), p >= 0.0);
    return 1.0 / max(length(float2(dot(across, right), dot(across, down))), 1e-6);
}

// How much of the pixel the clip of a turned call leaves. On each axis that is no
// more than the clip is wide, as the two smoothed edges of a thin one would leave half.
// `scale` is how many device pixels one pixel of the layer is on each axis.
static inline float cut_coverage(VOut in, float2 scale) {
    if (!has(TURNED) || (in.kind & 256u) == 0u) {
        return 1.0;
    }
    float2 inside = min(in.world - in.clip.xy, in.clip.zw - in.world) * scale;
    float2 on_axis = min(clamp(0.5 + inside, 0.0, 1.0), max((in.clip.zw - in.clip.xy) * scale, 0.0));
    return on_axis.x * on_axis.y;
}

fragment float4 fs(VOut in [[stage_in]], texture2d<float> atlas [[texture(0)]], texture2d<float> picture [[texture(1)]],
                   texture2d<float> emoji [[texture(2)]], constant Uniforms& u [[buffer(1)]]) {
    float scale = u.b.x * u.b.w;
    if (!has(TURNED)) {
        return shade(in, atlas, picture, emoji, scale, u);
    }
    // What a step to the next pixel is in the layer and in the box. Asked for before any branch.
    float2 right = dfdx(in.world), down = dfdy(in.world);
    float2 uv_right = dfdx(in.uv), uv_down = dfdy(in.uv);
    if ((in.kind & 512u) == 0u) {
        return shade(in, atlas, picture, emoji, scale, u) * cut_coverage(in, float2(scale));
    }
    scale = pixels_across(in, right, down);
    uint kind = in.kind & 255u;
    float4 color;
    if (kind == 1 || kind == 7 || kind == 8 || kind == 10) {
        // The texture is drawn smaller the further away it is, so more than one place of it is read for a pixel.
        const float2 places[4] = { float2(0.125, 0.375), float2(0.375, -0.125), float2(-0.125, -0.375), float2(-0.375, 0.125) };
        color = float4(0.0);
        for (int k = 0; k < 4; k++) {
            VOut one = in;
            one.uv += places[k].x * uv_right + places[k].y * uv_down;
            // An image finds its place in the texture from that in its box.
            one.local += places[k].x * right + places[k].y * down;
            color += 0.25 * shade(one, atlas, picture, emoji, scale, u);
        }
    } else {
        color = shade(in, atlas, picture, emoji, scale, u);
    }
    float2 step = float2(length(float2(right.x, down.x)), length(float2(right.y, down.y)));
    return color * cut_coverage(in, 1.0 / max(step, float2(1e-6)));
}

// A step of a blur, which writes the pixels at the corner of its target: see `StepNumbers` in organza-shell's blur.rs.
// The numbers are the size of the part that is read, how many of its pixels one written is wide, and how many pairs there
// are; the axis, and the weight of the middle; and for each two pairs how far from the middle the two
// places of a pair are, and the weight of each.
struct StepOut {
    float4 pos [[position]];
};

vertex StepOut vs_step(uint vid [[vertex_id]]) {
    // One triangle, whose half with the square corner is the target.
    float2 at = float2(float(vid & 1), float(vid >> 1)) * 4.0 - 1.0;
    return { float4(at, 0.0, 1.0) };
}

// The picture that is read, at the pixel `p` of it. Past its edges it goes on as in a mirror.
static inline float4 read_at(texture2d<float> picture, float2 size, float2 p) {
    constexpr sampler s(filter::linear, address::clamp_to_edge);
    float2 inside = clamp(size - abs(size - abs(p)), 0.5, size - 0.5);
    return picture.sample(s, inside / float2(picture.get_width(), picture.get_height()));
}

fragment float4 fs_step(StepOut in [[stage_in]], texture2d<float> picture [[texture(0)]],
                        constant float4* numbers [[buffer(0)]]) {
    float2 size = numbers[0].xy;
    float2 p = in.pos.xy * numbers[0].z;
    float2 axis = numbers[1].xy;
    float4 color = read_at(picture, size, p) * numbers[1].z;
    int pairs = int(numbers[0].w);
    for (int k = 0; k < pairs; k++) {
        float4 two = numbers[2 + k / 2];
        float2 pair = k % 2 == 0 ? two.xy : two.zw;
        color += (read_at(picture, size, p + axis * pair.x) + read_at(picture, size, p - axis * pair.x)) * pair.y;
    }
    return color;
}

// Where a box that a shader of its own fills lies. The fragment shader is an `organza::Shader`, whose input this is:
// `Fill` in organza-shaders says what each field means. The two instances of the box are the halves of what it is told.
struct FillOut {
    float4 pos [[position]];
    float2 at [[user(loc0)]];
    float4 box [[user(loc1), flat]];
    float4 moment [[user(loc2), flat]];
    float4 params [[user(loc3), flat]];
    float4 color0 [[user(loc4), flat]];
    float4 color1 [[user(loc5), flat]];
    float4 color2 [[user(loc6), flat]];
    float4 color3 [[user(loc7), flat]];
    float4 cut [[user(loc8), flat]];
    float opacity [[user(loc9), flat]];
};

vertex FillOut vs_fill(uint vid [[vertex_id]], const device Instance* halves [[buffer(0)]],
                       constant Uniforms& u [[buffer(1)]]) {
    Instance i = halves[0];
    Instance more = halves[1];
    float2 corner = float2(float(vid & 1), float(vid >> 1));
    float zoom = u.b.w;
    // How much a transform scales the box.
    float scale = more.border;
    float2 size = i.rect.zw;
    float4 cut = float4(-1e7, -1e7, 1e7, 1e7);
    float2 local, p;
    bool deep = u.warp.w > 0.0;
    float away = 1.0;
    if (u.turn.z > 0.0) {
        // The edges do not lie along the pixels, so the smoothed half of one is outside of the box.
        float2 pad = float2(1.0 / (u.b.x * zoom));
        if (deep) {
            pad = pixel_at(i.rect.xy + corner * size, u);
        }
        pad = any(size <= 0.0) ? float2(0.0) : pad;
        local = corner * (size + 2.0 * pad) - pad;
        float2 world = i.rect.xy + local;
        p = device_position(world, u);
        if (deep) {
            away = distance_at(world, u);
            p /= away;
        }
        cut = float4(max(i.clip.xy, u.cut.xy), min(i.clip.zw, u.cut.zw));
    } else {
        float2 lo = (u.a.zw + i.rect.xy * zoom) * u.b.x;
        float2 hi = (u.a.zw + (i.rect.xy + size) * zoom) * u.b.x;
        // The clip cuts the box here, to the pixels with their centre inside it.
        float4 clip = ceil((u.a.zwzw + i.clip * zoom) * u.b.x - 0.5);
        float2 whole = mix(lo, hi, corner);
        p = min(max(whole, clip.xy), max(clip.zw, clip.xy));
        local = corner * size + (p - whole) / (u.b.x * zoom);
    }
    FillOut o;
    o.pos = float4(p.x / u.a.x * 2.0 - 1.0, 1.0 - p.y / u.a.y * 2.0, depth_of(0, u), 1.0);
    if (deep) {
        // The place and the distance from the eye, so that all between the corners is seen in depth too.
        o.pos *= away;
    }
    o.at = local / scale;
    // In depth the scale is another one at each pixel, so the fragment shader works it out.
    o.box = float4(size / scale, i.border, deep ? 0.0 : u.b.x * zoom * scale);
    // One number holds how near the pointer is, from 0 to 255, and half the opacity.
    float near = floor(i.data.w);
    o.moment = float4(i.data.xyz, near / 255.0);
    o.params = more.data;
    o.color0 = unpack_unorm4x8_to_float(i.color);
    o.color1 = unpack_unorm4x8_to_float(i.border_color);
    o.color2 = unpack_unorm4x8_to_float(more.color);
    o.color3 = unpack_unorm4x8_to_float(more.border_color);
    o.cut = (cut - i.rect.xyxy) / scale;
    o.opacity = (i.data.w - near) * 2.0 * u.c.z;
    return o;
}
