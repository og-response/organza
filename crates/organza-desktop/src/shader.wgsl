// A port of organza-macos's shader.metal: the same constants, the same order and
// the same early discards. Layer coordinates are logical pixels; device pixels
// are logical pixels times the scale.

struct Uniforms {
    a: vec4<f32>,
    b: vec4<f32>,
    c: vec4<f32>,
    cut: vec4<f32>,
    turn: vec4<f32>,
};

// One texture to a group, so that a group takes one DX12 descriptor. The groups
// that change least come first: wgpu binds again every group from the first one
// that is set, and the uniforms are set for each item, the picture for some.
@group(0) @binding(0) var atlas: texture_2d<f32>;
@group(1) @binding(0) var emoji: texture_2d<f32>;
@group(2) @binding(0) var picture: texture_2d<f32>;
@group(3) @binding(0) var<uniform> u: Uniforms;
@group(3) @binding(1) var samp: sampler;

struct VIn {
    @builtin(vertex_index) vid: u32,
    @location(0) rect: vec4<f32>,
    @location(1) data: vec4<f32>,
    @location(2) clip: vec4<f32>,
    @location(3) color: u32,
    @location(4) border_color: u32,
    @location(5) border: f32,
    @location(6) kind: u32,
};

struct VOut {
    @builtin(position) pos: vec4<f32>,
    @location(0) local: vec2<f32>,
    @location(1) @interpolate(flat) size: vec2<f32>,
    @location(2) @interpolate(flat) clip: vec4<f32>,
    @location(3) @interpolate(flat) color: vec4<f32>,
    @location(4) @interpolate(flat) border_color: vec4<f32>,
    @location(5) @interpolate(flat) radii: vec4<f32>,
    @location(6) @interpolate(flat) extra: vec4<f32>,
    @location(7) world: vec2<f32>,
    @location(8) @interpolate(flat) border: f32,
    @location(9) @interpolate(flat) kind: u32,
    @location(10) @interpolate(flat) scale: f32,
    @location(11) uv: vec2<f32>,
    // 0: the pixel is tested against the clip. 1: the clip cuts nothing. 2: the
    // call is turned, and the clip is in layer coordinates, with a smoothed edge.
    @location(12) @interpolate(flat) open: u32,
};

const PI: f32 = 3.14159265358979;

@vertex
fn vs(i: VIn) -> VOut {
    var box = i.rect;
    let zoom = u.b.w;
    let px = 1.0 / (u.b.x * zoom);
    let corner = vec2<f32>(f32(i.vid & 1u), f32(i.vid >> 1u));
    if (i.kind == 3u) {
        let pad = i.data.x + px;
        let lo = min(i.rect.xy, i.rect.zw) - pad;
        let hi = max(i.rect.xy, i.rect.zw) + pad;
        box = vec4<f32>(lo, hi - lo);
    } else if (i.kind == 4u) {
        let lo = min(min(i.rect.xy, i.rect.zw), min(i.data.xy, i.data.zw)) - px;
        let hi = max(max(i.rect.xy, i.rect.zw), max(i.data.xy, i.data.zw)) + px;
        box = vec4<f32>(lo, hi - lo);
    } else if (i.kind == 5u) {
        let r = i.rect.z + i.rect.w + px;
        box = vec4<f32>(i.rect.xy - r, 2.0 * r, 2.0 * r);
    }
    if (i.kind == 0u && i.color == 0u && (i.border <= 0.0 || i.border_color == 0u)) {
        // A box that shows nothing, such as the place of a hover fill: no pixel to shade.
        box = vec4<f32>(box.xy, 0.0, 0.0);
    }
    var local = corner * box.zw;
    var world = box.xy + local;
    var placed = world * zoom;
    if (u.turn.z > 0.0) {
        // The edges do not lie along the pixels, so the smoothed half of one is
        // outside the box: half a texel of a mask, whose padding is empty, or a pixel of a shape.
        var pad = vec2<f32>(px);
        if (i.kind == 1u || i.kind == 8u) {
            pad = 0.5 * box.zw / max(i.data.zw, vec2<f32>(1.0));
        } else if (i.kind >= 2u && i.kind <= 5u) {
            pad = vec2<f32>(0.0);
        }
        pad = select(vec2<f32>(0.0), pad, all(box.zw > vec2<f32>(0.0)));
        local = corner * (box.zw + 2.0 * pad) - pad;
        world = box.xy + local;
        placed = vec2<f32>(world.x * u.turn.x - world.y * u.turn.y, world.x * u.turn.y + world.y * u.turn.x) * zoom;
    }
    let p = (u.a.zw + placed) * u.b.x;
    var o: VOut;
    o.pos = vec4<f32>(p.x / u.a.x * 2.0 - 1.0, 1.0 - p.y / u.a.y * 2.0, 0.0, 1.0);
    o.world = world;
    o.extra = i.rect;
    o.local = local;
    o.size = box.zw;
    o.clip = (u.a.zwzw + i.clip * zoom) * u.b.x;
    // The clip holds every pixel of the target, as NO_CLIP does: its test cannot discard.
    o.open = u32(all(o.clip.xy <= vec2<f32>(0.0)) && all(o.clip.zw >= u.a.xy));
    if (u.turn.z > 0.0) {
        o.clip = vec4<f32>(max(i.clip.xy, u.cut.xy), min(i.clip.zw, u.cut.zw));
        let cuts = any(o.clip.xy > box.xy - 2.0 * px) || any(o.clip.zw < box.xy + box.zw + 2.0 * px);
        o.open = select(1u, 2u, cuts);
    }
    o.color = unpack4x8unorm(i.color) * u.c.z;
    o.border_color = unpack4x8unorm(i.border_color) * u.c.z;
    o.radii = i.data;
    if (i.kind == 9u) {
        // An inset shadow has its corners here: each is a share of the largest, `border`.
        o.border_color = unpack4x8unorm(i.border_color) * i.border;
    }
    o.border = i.border;
    o.kind = i.kind;
    o.scale = u.b.x * zoom;
    let atlas_size = select(u.b.yz, vec2<f32>(u.c.x), i.kind == 8u);
    o.uv = (i.data.xy + corner * i.data.zw) / atlas_size;
    if (u.turn.z > 0.0) {
        o.uv = (i.data.xy + local / max(box.zw, vec2<f32>(1e-6)) * i.data.zw) / atlas_size;
    }
    return o;
}

fn rounded_box(p: vec2<f32>, half_size: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - half_size + r;
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

// tl, tr, br, bl
fn corner_radius(p: vec2<f32>, radii: vec4<f32>) -> f32 {
    if (p.x < 0.0) {
        if (p.y < 0.0) {
            return radii.x;
        }
        return radii.w;
    }
    if (p.y < 0.0) {
        return radii.y;
    }
    return radii.z;
}

fn gaussian(x: f32, sigma: f32) -> f32 {
    return exp(-(x * x) / (2.0 * sigma * sigma)) / (sqrt(2.0 * PI) * sigma);
}

// The error function, as a fast approximation (Abramowitz and Stegun style).
fn erf2(v: vec2<f32>) -> vec2<f32> {
    let s = sign(v);
    let a = abs(v);
    var x = 1.0 + (0.278393 + (0.230389 + 0.078108 * (a * a)) * a) * a;
    x = x * x;
    return s - s / (x * x);
}

// Blur along x of a rounded box with half size `half_size` and corner `corner`, at row y.
fn blur_along_x(x: f32, y: f32, sigma: f32, corner: f32, half_size: vec2<f32>) -> f32 {
    let delta = min(half_size.y - corner - abs(y), 0.0);
    let curved = half_size.x - corner + sqrt(max(0.0, corner * corner - delta * delta));
    let integral = 0.5 + 0.5 * erf2((x + vec2<f32>(-curved, curved)) * (sqrt(0.5) / sigma));
    return integral.y - integral.x;
}

// p: position relative to the shape's centre, logical pixels.
fn shadow_alpha(p: vec2<f32>, half_size: vec2<f32>, corner: f32, sigma: f32) -> f32 {
    let low = p.y - half_size.y;
    let high = p.y + half_size.y;
    let first = clamp(-3.0 * sigma, low, high);
    let last = clamp(3.0 * sigma, low, high);
    let width = (last - first) / 4.0;
    var y = first + width * 0.5;
    var value = 0.0;
    for (var i = 0; i < 4; i = i + 1) {
        value = value + blur_along_x(p.x, p.y - y, sigma, corner, half_size) * gaussian(y, sigma) * width;
        y = y + width;
    }
    return value;
}

// A shadow inside the box: what the box has outside its hole, which is the box
// moved by the offset (data.xy) and shrunk by the spread (data.z), blurred by data.w.
fn inset_shadow(v: VOut) -> vec4<f32> {
    let half_size = v.size * 0.5;
    let p = v.local - half_size;
    let inside = clamp(0.5 - rounded_box(p, half_size, corner_radius(p, v.border_color)) * v.scale, 0.0, 1.0);
    if (inside <= 0.0) {
        discard;
    }
    let half_hole = half_size - v.radii.z;
    if (min(half_hole.x, half_hole.y) <= 0.0) {
        return v.color * inside;
    }
    let q = p - v.radii.xy;
    // A square corner stays square, also when a negative spread grows the hole.
    let r = corner_radius(q, v.border_color);
    let corner = select(0.0, clamp(r - v.radii.z, 0.0, min(half_hole.x, half_hole.y)), r > 0.0);
    if (v.radii.w <= 0.0) {
        // The part of the box's own coverage that the hole leaves, so an edge they share shows nothing.
        let hole = clamp(0.5 - rounded_box(q, half_hole, corner) * v.scale, 0.0, 1.0);
        return v.color * (inside - min(inside, hole));
    }
    let sigma = max(v.radii.w * 0.5, 0.5 / v.scale);
    return v.color * (inside * (1.0 - clamp(shadow_alpha(q, half_hole, corner, sigma), 0.0, 1.0)));
}

// Whether the pixel is outside the instance's clip.
fn clipped(v: VOut) -> bool {
    return v.open == 0u && (any(v.pos.xy < v.clip.xy) || any(v.pos.xy >= v.clip.zw));
}

// How much of the pixel the clip of a turned call leaves. On each axis that is no
// more than the clip is wide, as the two smoothed edges of a thin one would leave half.
fn cut_coverage(v: VOut) -> f32 {
    let inside = min(v.world - v.clip.xy, v.clip.zw - v.world) * v.scale;
    let wide = max((v.clip.zw - v.clip.xy) * v.scale, vec2<f32>(0.0));
    let left = min(clamp(0.5 + inside, vec2<f32>(0.0), vec2<f32>(1.0)), wide);
    return left.x * left.y;
}

@fragment
fn fs(v: VOut) -> @location(0) vec4<f32> {
    if (v.open == 2u) {
        let left = cut_coverage(v);
        if (left <= 0.0) {
            discard;
        }
        return every_kind(v) * left;
    }
    if (clipped(v)) {
        discard;
    }
    return every_kind(v);
}

// Every kind. The kinds that read a texture come first.
fn every_kind(v: VOut) -> vec4<f32> {
    if (v.kind == 1u) {
        // Glyph masks: their atlas comes in a later step, so this draws nothing yet.
        return v.color * textureSampleLevel(atlas, samp, v.uv, 0.0).r;
    }
    if (v.kind == 8u) {
        // Emoji: their atlas comes in a later step, so this draws nothing yet.
        return textureSampleLevel(emoji, samp, v.uv, 0.0) * v.color.a;
    }
    if (v.kind == 7u) {
        let half_size = v.size * 0.5;
        let d = rounded_box(v.local - half_size, half_size, v.border) * v.scale;
        let coverage = clamp(0.5 - d, 0.0, 1.0);
        if (coverage <= 0.0) {
            discard;
        }
        let uv = mix(v.radii.xy, v.radii.zw, v.local / v.size);
        return textureSampleLevel(picture, samp, uv, 0.0) * (coverage * v.color.a);
    }
    return shape(v);
}

// The kinds that read no texture: quads, shadows, gradients, lines, quadrilaterals
// and arcs. A software rasterizer runs a texture read for every pixel when the
// shader holds one, even in a branch the pixel does not take (the compiler
// hoists it): on WARP a frame of the showcase took 115 ms with `fs` and 8 ms
// without the reads. A renderer on a software adapter draws these kinds with
// this entry point; the pixels are the same.
@fragment
fn fs_shape(v: VOut) -> @location(0) vec4<f32> {
    if (v.open == 2u) {
        let left = cut_coverage(v);
        if (left <= 0.0) {
            discard;
        }
        return shape(v) * left;
    }
    if (clipped(v)) {
        discard;
    }
    return shape(v);
}

fn shape(v: VOut) -> vec4<f32> {
    if (v.kind == 6u) {
        let half_gradient = v.size * 0.5;
        let q = v.local - half_gradient;
        let a = v.border;
        let dir = vec2<f32>(sin(a), -cos(a));
        let len = abs(v.size.x * sin(a)) + abs(v.size.y * cos(a));
        let t = clamp(dot(q, dir) / max(len, 1e-4) + 0.5, 0.0, 1.0);
        let r = corner_radius(q, v.radii);
        let d = rounded_box(q, half_gradient, r) * v.scale;
        let coverage = clamp(0.5 - d, 0.0, 1.0);
        if (coverage <= 0.0) {
            discard;
        }
        return mix(v.color, v.border_color, t) * coverage;
    }
    if (v.kind == 9u) {
        return inset_shadow(v);
    }
    if (v.kind >= 3u) {
        // d: distance outside the shape in device pixels.
        var d: f32;
        if (v.kind == 3u) {
            let a = v.extra.xy;
            let ba = v.extra.zw - a;
            let pa = v.world - a;
            let h = clamp(dot(pa, ba) / max(dot(ba, ba), 1e-6), 0.0, 1.0);
            d = (length(pa - ba * h) - v.radii.x) * v.scale;
        } else if (v.kind == 4u) {
            var pts = array<vec2<f32>, 4>(v.extra.xy, v.extra.zw, v.radii.xy, v.radii.zw);
            var area = 0.0;
            for (var k = 0; k < 4; k = k + 1) {
                let a = pts[k];
                let b = pts[(k + 1) % 4];
                area = area + a.x * b.y - a.y * b.x;
            }
            var side = -1.0;
            if (area >= 0.0) {
                side = 1.0;
            }
            d = -1e9;
            for (var k = 0; k < 4; k = k + 1) {
                let e = pts[(k + 1) % 4] - pts[k];
                let len = length(e);
                if (len < 1e-5) {
                    continue;
                }
                let q = v.world - pts[k];
                var out_dist = -side * (e.x * q.y - e.y * q.x) / len * v.scale;
                // Vertical edges are cut hard so that neighbours share them without a seam.
                if (abs(e.x) < 1e-4) {
                    if (out_dist > 0.0) {
                        out_dist = 1e9;
                    } else {
                        out_dist = -1e9;
                    }
                }
                d = max(d, out_dist);
            }
        } else {
            let q = v.world - v.extra.xy;
            let len = length(q);
            let ring = (abs(len - v.extra.z) - v.extra.w) * v.scale;
            var t = atan2(q.x, -q.y) - v.radii.x;
            t = t - 2.0 * PI * floor(t / (2.0 * PI));
            let sweep = v.radii.y;
            var edge = 0.0;
            if (t <= sweep) {
                edge = -min(t, sweep - t);
            } else {
                edge = min(t - sweep, 2.0 * PI - t);
            }
            d = max(ring, edge * len * v.scale);
        }
        let coverage = clamp(0.5 - d, 0.0, 1.0);
        if (coverage <= 0.0) {
            discard;
        }
        return v.color * coverage;
    }
    let half_size = v.size * 0.5;
    let p = v.local - half_size;
    if (v.kind == 2u) {
        // The box is the instance less its 1.5 sigma padding; sigma is half the blur radius.
        let half_shape = half_size - 1.5 * v.border;
        let sigma = max(v.border * 0.5, 0.5 / v.scale);
        let corner = min(corner_radius(p, v.radii), min(half_shape.x, half_shape.y));
        return v.color * shadow_alpha(p, half_shape, corner, sigma);
    }
    let r = corner_radius(p, v.radii);
    let d = rounded_box(p, half_size, r) * v.scale;
    if (v.border <= 0.0 && d <= -0.6) {
        // Well inside: the coverage is 1. The margin past -0.5 keeps rounding from putting it below 1.
        return v.color;
    }
    let coverage = clamp(0.5 - d, 0.0, 1.0);
    if (coverage <= 0.0) {
        discard;
    }
    var color = v.color;
    if (v.border > 0.0) {
        let inner_r = max(r - v.border, 0.0);
        let di = rounded_box(p, half_size - v.border, inner_r) * v.scale;
        // shortcut: no pixel changes without it.
        if (d <= -0.6 && di <= -0.6) {
            // Well inside the inner edge: the border adds nothing. The fill,
            // and with no fill nothing to blend at all.
            if (all(v.color == vec4<f32>(0.0))) {
                discard;
            }
            return v.color;
        }
        // end shortcut
        let in_border = clamp(0.5 + di, 0.0, 1.0);
        color = mix(v.color, v.border_color, in_border);
    }
    return color * coverage;
}
