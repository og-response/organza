// The shapes of organza-desktop's shader.wgsl and organza-macos's shader.metal:
// the same constants, the same order and the same early returns. Layer
// coordinates are logical pixels; device pixels are logical pixels times the scale.
//
// The renderer runs the bytecode in `shaders`, which a test makes from this
// file. `KINDS` is the set of kinds a pixel shader draws, one bit for each
// `KIND_*`, and `TURNED` is defined for the calls that do not lie along the pixels.

#ifndef KINDS
#define KINDS 0xfff
#endif

bool has(uint kind) {
    return ((uint(KINDS) >> kind) & 1u) != 0u;
}

// target: the size of the target in device pixels, the scale, and how many pixels of a
// blurred picture one of the target is wide.
// atlas: one over the side of the mask atlas and of the colour atlas, then the device pixel
// at the corner of a blurred picture.
cbuffer Frame : register(b0) {
    float4 target;
    float4 atlas;
};

// Five to a draw call.
// 0: the layer's offset in logical pixels, its zoom, and its opacity.
// 1: the call's clip in whole device pixels, as its corners.
// 2: the cut of a turned call, in layer coordinates, as its corners.
// 3: where a step along the x axis of a turned call's layer goes, and one along its y axis.
// 4: for a call that stands in depth: what a step along each axis adds to the distance
//    from the eye, the distance of the layer's origin, and 1. Else 0, 0, 1 and 0.
Buffer<float4> calls : register(t0);

Texture2D<float> masks : register(t0);
Texture2D<float4> emoji : register(t1);
Texture2D<float4> picture : register(t2);
SamplerState linear_clamp : register(s0);

struct Instance {
    float4 rect : RECT;
    float4 data : DATA;
    float4 clip : CLIP;
    float4 color : COLOR;
    float4 border_color : EDGE;
    float border : BORDER;
    uint kind : KIND;
    // The index of the draw call times four, and the corner.
    uint corner : CORNER;
};

struct Pixel {
    float4 pos : SV_Position;
    nointerpolation float4 color : COLOR;
    // Where the pixel is: from the centre of the box, or in layer coordinates
    // for lines, quadrilaterals and arcs. Then its place in a texture.
    float4 at : AT;
    // Half the size of the box, the border, and device pixels per layer pixel.
    nointerpolation float4 box : BOX;
    nointerpolation float4 radii : RADII;
    nointerpolation float4 border_color : EDGE;
    nointerpolation uint kind : KIND;
    // As far from the centre of a box as this, on each axis, a pixel has the fill
    // alone: no edge, border or corner. Negative for what is not a box.
    nointerpolation float2 inner : INNER;
#ifdef TURNED
    // 1 when the clip cuts any of the box, and 2 more for a call that stands in depth.
    nointerpolation uint cut : CUT;
    float2 world : WORLD;
    nointerpolation float4 clip : CLIP;
#endif
    nointerpolation float4 extra : EXTRA;
};

static const float PI = 3.14159265358979;

// The box an instance covers, in layer coordinates. Strokes, polygons and arcs
// cover their bounds and one more pixel, `px`, for the smoothed edge.
float4 covered(Instance i, float px) {
    if (i.kind == 3u) {
        float pad = i.data.x + px;
        float2 lo = min(i.rect.xy, i.rect.zw) - pad;
        float2 hi = max(i.rect.xy, i.rect.zw) + pad;
        return float4(lo, hi - lo);
    }
    if (i.kind == 4u) {
        float2 lo = min(min(i.rect.xy, i.rect.zw), min(i.data.xy, i.data.zw)) - px;
        float2 hi = max(max(i.rect.xy, i.rect.zw), max(i.data.xy, i.data.zw)) + px;
        return float4(lo, hi - lo);
    }
    if (i.kind == 5u) {
        float r = i.rect.z + i.rect.w + px;
        return float4(i.rect.xy - r, 2.0 * r, 2.0 * r);
    }
    if (i.kind == 0u && all(i.color == 0.0) && (i.border <= 0.0 || all(i.border_color == 0.0))) {
        // A box that shows nothing, such as the place of a hover fill: no pixel to shade.
        return float4(i.rect.xy, 0.0, 0.0);
    }
    return i.rect;
}

#ifdef TURNED
// How far the point `world` of a layer in depth is from the eye, and never 0.
float distance_at(float2 world, float4 warp) {
    float away = world.x * warp.x + world.y * warp.y + warp.z;
    return abs(away) < 1e-5 ? 1e-5 : away;
}

// How far a device pixel reaches at the point `world` of a layer in depth, along the layer's
// x axis across an upright edge and along its y axis across a level one. A layer seen from its
// side has no such length, so it ends somewhere.
float2 pixel_at(float2 world, float2 origin, float4 turn, float4 warp) {
    float away = max(distance_at(world, warp), 1e-3);
    float2 at = (origin + world.x * turn.xy + world.y * turn.zw) / away;
    float2 along_x = (turn.xy - at * warp.x) / away;
    float2 along_y = (turn.zw - at * warp.y) / away;
    float area = max(abs(along_x.x * along_y.y - along_x.y * along_y.x), 1e-6);
    return min(float2(length(along_y), length(along_x)) / (area * target.z), 64.0);
}
#endif

Pixel vs(Instance i) {
    uint call = (i.corner >> 2u) * 5u;
    float2 corner = float2(float(i.corner & 1u), float((i.corner >> 1u) & 1u));
    float4 place = calls.Load(int(call));
    float4 bounds = calls.Load(int(call + 1u));
    float zoom = place.z;
    float scale = target.z;
    float px = 1.0 / (scale * zoom);
    float4 box = covered(i, px);
    float2 local = corner * box.zw;
    Pixel o;
#ifdef TURNED
    float4 cut = calls.Load(int(call + 2u));
    float4 turn = calls.Load(int(call + 3u));
    float4 warp = calls.Load(int(call + 4u));
    bool deep = warp.w > 0.0;
    float2 pad = px;
    if (deep) {
        // How far a device pixel reaches in the layer, across the box and down it, here at this corner.
        pad = pixel_at(box.xy + corner * box.zw, place.xy, turn, warp);
        px = max(pad.x, pad.y);
        box = covered(i, px);
    }
    // The edges do not lie along the pixels, so the smoothed half of one is
    // outside the box: half a texel of a mask, whose padding is empty, or a pixel of a shape.
    if (i.kind == 1u || i.kind == 8u || i.kind == 10u) {
        pad = 0.5 * box.zw / max(i.data.zw, 1.0);
    } else if (i.kind >= 2u && i.kind <= 5u) {
        pad = 0.0;
    }
    pad = all(box.zw > 0.0) ? pad : 0.0;
    local = corner * (box.zw + 2.0 * pad) - pad;
    float2 world = box.xy + local;
    float2 placed = (world.x * turn.xy + world.y * turn.zw) * zoom;
    float away = deep ? distance_at(world, warp) : 1.0;
    float2 p = (place.xy + placed) * scale;
    if (deep) {
        p /= away;
    }
    o.clip = float4(max(i.clip.xy, cut.xy), min(i.clip.zw, cut.zw));
    o.cut = any(o.clip.xy > box.xy - 2.0 * px) || any(o.clip.zw < box.xy + box.zw + 2.0 * px) ? 1u : 0u;
    o.cut += deep ? 2u : 0u;
    o.world = world;
#else
    // The box is cut to the clips here, so no pixel is tested against them. A
    // pixel is inside a clip when its centre is, which is between the whole pixels nearest its edges.
    float2 lo = (place.xy + box.xy * zoom) * scale;
    float2 hi = (place.xy + (box.xy + box.zw) * zoom) * scale;
    float4 clip = ceil((place.xyxy + i.clip * zoom) * scale - 0.5);
    float2 first = max(clip.xy, bounds.xy);
    float2 last = max(min(clip.zw, bounds.zw), first);
    float2 whole = corner > 0.0 ? hi : lo;
    float2 p = clamp(whole, first, last);
    local += (p - whole) * px;
    float2 world = box.xy + local;
#endif
    o.pos = float4(p.x / target.x * 2.0 - 1.0, 1.0 - p.y / target.y * 2.0, 0.0, 1.0);
    o.color = i.color * place.w;
    o.border_color = i.border_color * place.w;
    if (i.kind == 9u) {
        // An inset shadow has its corners here: each is a share of the largest, `border`.
        o.border_color = i.border_color * i.border;
    }
    float side = i.kind == 8u ? atlas.y : atlas.x;
    o.at.xy = i.kind >= 3u && i.kind <= 5u ? world : local - 0.5 * box.zw;
    o.at.zw = (i.data.xy + local / max(box.zw, 1e-6) * i.data.zw) * side;
    if (i.kind == 7u) {
        o.at.zw = lerp(i.data.xy, i.data.zw, local / max(box.zw, 1e-6));
    }
    o.box = float4(0.5 * box.zw, i.border, scale * zoom);
    o.radii = i.data;
    o.kind = i.kind;
    // The margin is that of `box_color`.
    float edge = max(max(max(i.data.x, i.data.y), max(i.data.z, i.data.w)), i.border);
    o.inner = i.kind == 0u ? 0.5 * box.zw - edge - 0.6 * px : -1.0;
    o.extra = i.rect;
    if (i.kind == 11u) {
        // The pixel of the target at the corner of the blurred picture, and how many of its pixels one is wide.
        o.extra = float4(atlas.zw, target.w, 0.0);
    }
#ifdef TURNED
    if (deep) {
        // The place and the distance from the eye, so that all between the corners is seen in depth too.
        o.pos = float4(o.pos.xy * away, 0.0, away);
        // The edges are smoothed over another length at each pixel, so no pixel is known to be inside of them here.
        o.inner = -1.0;
    }
#endif
    return o;
}

float rounded_box(float2 p, float2 half_size, float r) {
    float2 q = abs(p) - half_size + r;
    return length(max(q, 0.0)) + min(max(q.x, q.y), 0.0) - r;
}

// tl, tr, br, bl
float corner_radius(float2 p, float4 radii) {
    float2 side = p.y < 0.0 ? radii.xy : radii.wz;
    return p.x < 0.0 ? side.x : side.y;
}

float gaussian(float x, float sigma) {
    return exp(-(x * x) / (2.0 * sigma * sigma)) / (sqrt(2.0 * PI) * sigma);
}

// The error function, as a fast approximation (Abramowitz and Stegun style).
float2 erf2(float2 v) {
    float2 s = sign(v);
    float2 a = abs(v);
    float2 x = 1.0 + (0.278393 + (0.230389 + 0.078108 * (a * a)) * a) * a;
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
    float from = clamp(-3.0 * sigma, low, high);
    float to = clamp(3.0 * sigma, low, high);
    float width = (to - from) / 4.0;
    float y = from + width * 0.5;
    float value = 0.0;
    [unroll] for (int k = 0; k < 4; k++) {
        value += blur_along_x(p.x, p.y - y, sigma, corner, half_size) * gaussian(y, sigma) * width;
        y += width;
    }
    return value;
}

// A shadow inside the box: what the box has outside its hole, which is the box
// moved by the offset (radii.xy) and shrunk by the spread (radii.z), blurred by radii.w.
// How much of the shadow's colour the pixel has.
float inset_shadow(Pixel v) {
    float2 half_size = v.box.xy;
    float scale = v.box.w;
    float2 p = v.at.xy;
    float inside = saturate(0.5 - rounded_box(p, half_size, corner_radius(p, v.border_color)) * scale);
    float2 half_hole = half_size - v.radii.z;
    float least = min(half_hole.x, half_hole.y);
    if (least <= 0.0) {
        return inside;
    }
    float2 q = p - v.radii.xy;
    // A square corner stays square, also when a negative spread grows the hole.
    float r = corner_radius(q, v.border_color);
    float corner = r > 0.0 ? clamp(r - v.radii.z, 0.0, least) : 0.0;
    if (v.radii.w <= 0.0) {
        // The part of the box's own coverage that the hole leaves, so an edge they share shows nothing.
        float hole = saturate(0.5 - rounded_box(q, half_hole, corner) * scale);
        return inside - min(inside, hole);
    }
    float sigma = max(v.radii.w * 0.5, 0.5 / scale);
    return inside * (1.0 - saturate(shadow_alpha(q, half_hole, corner, sigma)));
}

// The distance outside of a line, in layer pixels.
float outside_line(Pixel v) {
    float2 a = v.extra.xy;
    float2 ba = v.extra.zw - a;
    float2 pa = v.at.xy - a;
    float h = saturate(dot(pa, ba) / max(dot(ba, ba), 1e-6));
    return length(pa - ba * h) - v.radii.x;
}

// The distance outside of a quadrilateral, in layer pixels.
float outside_poly(Pixel v) {
    float2 pts[5] = { v.extra.xy, v.extra.zw, v.radii.xy, v.radii.zw, v.extra.xy };
    float area = 0.0;
    [unroll] for (int k = 0; k < 4; k++) {
        area += pts[k].x * pts[k + 1].y - pts[k].y * pts[k + 1].x;
    }
    float side = area >= 0.0 ? 1.0 : -1.0;
    float d = -1e9;
    [unroll] for (int j = 0; j < 4; j++) {
        float2 e = pts[j + 1] - pts[j];
        float len = length(e);
        float2 q = v.at.xy - pts[j];
        float beyond = -side * (e.x * q.y - e.y * q.x) / max(len, 1e-5);
        // Vertical edges are cut hard so that neighbours share them without a seam.
        if (abs(e.x) < 1e-4) {
            beyond = beyond > 0.0 ? 1e9 : -1e9;
        }
        d = len < 1e-5 ? d : max(d, beyond);
    }
    return d;
}

// The distance outside of an arc, in layer pixels.
float outside_arc(Pixel v) {
    float2 q = v.at.xy - v.extra.xy;
    float len = length(q);
    float ring = abs(len - v.extra.z) - v.extra.w;
    float t = atan2(q.x, -q.y) - v.radii.x;
    t -= 2.0 * PI * floor(t / (2.0 * PI));
    float sweep = v.radii.y;
    float edge = t <= sweep ? -min(t, sweep - t) : min(t - sweep, 2.0 * PI - t);
    return max(ring, edge * len);
}

// A box: its fill, its border and its corners.
float4 box_color(Pixel v) {
    float2 p = v.at.xy;
    float2 half_size = v.box.xy;
    float border = v.box.z;
    float scale = v.box.w;
    float r = corner_radius(p, v.radii);
    float d = rounded_box(p, half_size, r) * scale;
    // Well inside the coverage is 1. The margin past -0.5 keeps rounding from putting it below 1.
    float coverage = d <= -0.6 ? 1.0 : saturate(0.5 - d);
    float4 color = v.color;
    [branch] if (border > 0.0) {
        float di = rounded_box(p, half_size - border, max(r - border, 0.0)) * scale;
        // Well inside the inner edge the border adds nothing.
        float in_border = d <= -0.6 && di <= -0.6 ? 0.0 : saturate(0.5 + di);
        color = lerp(v.color, v.border_color, in_border);
    }
    return color * coverage;
}

// The gradient line is as long as CSS's: it runs through the centre along dir.
float4 gradient_color(Pixel v) {
    float2 dir = float2(sin(v.box.z), -cos(v.box.z));
    float len = abs(2.0 * v.box.x * dir.x) + abs(2.0 * v.box.y * dir.y);
    float t = saturate(dot(v.at.xy, dir) / max(len, 1e-4) + 0.5);
    return lerp(v.color, v.border_color, t);
}

// How much of the pixel a box with rounded corners covers.
float box_coverage(Pixel v) {
    return saturate(0.5 - rounded_box(v.at.xy, v.box.xy, corner_radius(v.at.xy, v.radii)) * v.box.w);
}

// The box is the instance less its 1.5 sigma padding; sigma is half the blur radius.
float outer_shadow(Pixel v) {
    float2 half_shape = v.box.xy - 1.5 * v.box.z;
    float sigma = max(v.box.z * 0.5, 0.5 / v.box.w);
    float corner = min(corner_radius(v.at.xy, v.radii), min(half_shape.x, half_shape.y));
    return shadow_alpha(v.at.xy, half_shape, corner, sigma);
}

// The colour of a pixel of an instance. Textures are read linearly, so that what a
// transform scales stays smooth: at zoom 1 a glyph reads whole texels.
float4 shade(Pixel v) {
    float4 color = 0.0;
    [branch] if (has(0) && all(abs(v.at.xy) <= v.inner)) {
        // Most of a page is the inside of boxes.
        color = v.color;
    } else if (has(0) && v.kind == 0u) {
        color = box_color(v);
    } else if (has(1) && v.kind == 1u) {
        color = v.color * masks.SampleLevel(linear_clamp, v.at.zw, 0.0);
    } else if (has(2) && v.kind == 2u) {
        color = v.color * outer_shadow(v);
    } else if (has(8) && v.kind == 8u) {
        // An emoji: its premultiplied colours, faded by the alpha of the text colour and the opacity.
        color = emoji.SampleLevel(linear_clamp, v.at.zw, 0.0) * v.color.a;
    } else if (has(7) && v.kind == 7u) {
        // The image fills the box, cut to the rounded corner, or has a round hole in its middle.
        float outside = v.box.z < 0.0 ? -v.box.z - length(v.at.xy) : rounded_box(v.at.xy, v.box.xy, v.box.z);
        float coverage = saturate(0.5 - outside * v.box.w);
        color = picture.SampleLevel(linear_clamp, v.at.zw, 0.0) * (coverage * v.color.a);
    } else if (has(6) && v.kind == 6u) {
        color = gradient_color(v) * box_coverage(v);
    } else if (has(10) && v.kind == 10u) {
        // A letter whose colour is that of a gradient over its box.
        color = gradient_color(v) * masks.SampleLevel(linear_clamp, v.at.zw, 0.0);
    } else if (has(11) && v.kind == 11u) {
        // What is behind the box, blurred.
        float2 size;
        picture.GetDimensions(size.x, size.y);
        color = picture.SampleLevel(linear_clamp, (v.pos.xy - v.extra.xy) * v.extra.z / size, 0.0) * (box_coverage(v) * v.color.a);
    } else if (has(9) && v.kind == 9u) {
        color = v.color * inset_shadow(v);
    } else if (has(3) && v.kind == 3u) {
        color = v.color * saturate(0.5 - outside_line(v) * v.box.w);
    } else if (has(4) && v.kind == 4u) {
        color = v.color * saturate(0.5 - outside_poly(v) * v.box.w);
    } else if (has(5) && v.kind == 5u) {
        color = v.color * saturate(0.5 - outside_arc(v) * v.box.w);
    }
    return color;
}

#ifdef TURNED
// How many device pixels one pixel of a layer in depth is, across the edge nearest to `v`. A step to
// the next pixel to the right is `right` in the layer, and one down is `down`.
float pixels_across(Pixel v, float2 right, float2 down) {
    if (v.kind >= 3u && v.kind <= 5u) {
        // The edge of a line, a quadrilateral or an arc may run any way, so this is the mean.
        return 1.0 / sqrt(max(abs(right.x * down.y - right.y * down.x), 1e-9));
    }
    float r = corner_radius(v.at.xy, v.radii);
    if (v.kind == 7u) {
        r = v.box.z;
    } else if (v.kind == 9u) {
        r = corner_radius(v.at.xy, v.border_color);
    }
    float2 q = abs(v.at.xy) - v.box.xy + r;
    float2 across = q.x > q.y ? float2(1.0, 0.0) : float2(0.0, 1.0);
    if (q.x > 0.0 && q.y > 0.0) {
        across = q / max(length(q), 1e-6);
    }
    across *= v.at.xy >= 0.0 ? 1.0 : -1.0;
    return 1.0 / max(length(float2(dot(across, right), dot(across, down))), 1e-6);
}

// How much of the pixel the clip of a turned call leaves. On each axis that is no
// more than the clip is wide, as the two smoothed edges of a thin one would leave half.
// `scale` is how many device pixels one pixel of the layer is on each axis.
float cut_coverage(Pixel v, float2 scale) {
    float2 inside = min(v.world - v.clip.xy, v.clip.zw - v.world) * scale;
    float2 wide = max((v.clip.zw - v.clip.xy) * scale, 0.0);
    float2 left = min(saturate(0.5 + inside), wide);
    return left.x * left.y;
}
#endif

float4 ps(Pixel v) : SV_Target {
#ifdef TURNED
    // What a step to the next pixel is in the layer and in the texture. Asked for before any branch.
    float4 right = float4(ddx(v.world), ddx(v.at.zw));
    float4 down = float4(ddy(v.world), ddy(v.at.zw));
    float2 scale = v.box.w;
    float2 uv = v.at.zw;
    float2 by = 0.0;
    int places = 1;
    [branch] if (v.cut >= 2u) {
        v.box.w = pixels_across(v, right.xy, down.xy);
        scale = 1.0 / max(float2(length(float2(right.x, down.x)), length(float2(right.y, down.y))), 1e-6);
        if (v.kind == 1u || v.kind == 7u || v.kind == 8u || v.kind == 10u) {
            // The texture is drawn smaller the further away it is, so more than one place of it is read for a pixel.
            places = 4;
            by = float2(0.125, 0.375);
        }
    }
    // A loop, so that the shader holds `shade` once.
    float4 color = 0.0;
    [loop] for (int k = 0; k < places; k++) {
        v.at.zw = uv + by.x * right.zw + by.y * down.zw;
        color += shade(v);
        by = float2(by.y, -by.x);
    }
    color /= float(places);
    return color * ((v.cut & 1u) != 0u ? cut_coverage(v, scale) : 1.0);
#else
    return shade(v);
#endif
}

// A step of a blur, which writes the pixels at the corner of its target: see `StepNumbers` in organza-shell's blur.rs.
// step_read: the size of the part that is read, how many of its pixels one written is wide, and how many pairs there are.
// step_axis: the axis, and the weight of the middle.
// step_pairs: how far from the middle the two places of a pair are, and the weight of each, for two pairs.
cbuffer Step : register(b1) {
    float4 step_read;
    float4 step_axis;
    float4 step_pairs[3];
};

struct StepPixel {
    float4 pos : SV_Position;
    nointerpolation float4 read : READ;
    nointerpolation float4 axis : AXIS;
    nointerpolation float4 pairs_1 : PAIRS1;
    nointerpolation float4 pairs_2 : PAIRS2;
    nointerpolation float4 pairs_3 : PAIRS3;
};

StepPixel vs_step(uint corner : SV_VertexID) {
    // One triangle, whose half with the square corner is the target.
    float2 at = float2(float(corner & 1u), float((corner >> 1u) & 1u)) * 4.0 - 1.0;
    StepPixel o;
    o.pos = float4(at, 0.0, 1.0);
    o.read = step_read;
    o.axis = step_axis;
    o.pairs_1 = step_pairs[0];
    o.pairs_2 = step_pairs[1];
    o.pairs_3 = step_pairs[2];
    return o;
}

// The picture that is read, at the pixel `p` of it. Past its edges it goes on as in a mirror.
float4 read_at(StepPixel v, float2 p) {
    float2 size = v.read.xy;
    float2 inside = clamp(size - abs(size - abs(p)), 0.5, size - 0.5);
    float2 whole;
    picture.GetDimensions(whole.x, whole.y);
    return picture.SampleLevel(linear_clamp, inside / whole, 0.0);
}

float4 read_pair(StepPixel v, float2 p, float2 pair) {
    float2 off = v.axis.xy * pair.x;
    return (read_at(v, p + off) + read_at(v, p - off)) * pair.y;
}

float4 ps_step(StepPixel v) : SV_Target {
    float2 p = v.pos.xy * v.read.z;
    float4 color = read_at(v, p) * v.axis.z;
    [branch] if (v.read.w > 0.0) {
        color += read_pair(v, p, v.pairs_1.xy) + read_pair(v, p, v.pairs_1.zw);
    }
    [branch] if (v.read.w > 2.0) {
        color += read_pair(v, p, v.pairs_2.xy) + read_pair(v, p, v.pairs_2.zw);
    }
    [branch] if (v.read.w > 4.0) {
        color += read_pair(v, p, v.pairs_3.xy) + read_pair(v, p, v.pairs_3.zw);
    }
    return color;
}
