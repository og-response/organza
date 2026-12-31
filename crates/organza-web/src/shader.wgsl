// The shapes of organza-windows's shader.hlsl and organza-macos's shader.metal:
// the same constants, the same order and the same early returns. Layer
// coordinates are logical pixels; device pixels are logical pixels times the scale.
//
// The renderer runs the SPIR-V in `shaders`, which a test makes from this file.
// It puts another number in place of that of `KINDS`: the set of kinds a pixel
// shader draws, one bit for each `KIND_*`. The entry points with `turned` in
// their name are for the calls that do not lie along the pixels.
//
// The clip space is that of WebGPU: y grows upwards. A test makes this file from that of organza-linux.

const KINDS: u32 = 0xfffu;

fn has(kind: u32) -> bool {
    return ((KINDS >> kind) & 1u) != 0u;
}

struct Call {
    // The layer's offset in logical pixels, its zoom, and its opacity.
    place: vec4<f32>,
    // The call's clip in whole device pixels, as its corners.
    bounds: vec4<f32>,
    // The cut of a turned call, in layer coordinates, as its corners.
    cut: vec4<f32>,
    // Where a step along the x axis of a turned call's layer goes, and one along its y axis.
    turn: vec4<f32>,
    // For a call that stands in depth: what a step along each axis adds to the distance
    // from the eye, the distance of the layer's origin, and 1. Else 0, 0, 1 and 0.
    warp: vec4<f32>,
    // The size of the target in device pixels, the scale, and how many pixels of a blurred
    // picture one of the target is wide.
    target_size: vec4<f32>,
    // One over the side of the mask atlas and of the colour atlas, then the device pixel at
    // the corner of a blurred picture.
    atlas: vec4<f32>,
};

@group(2) @binding(0) var<uniform> call: Call;

@group(0) @binding(0) var masks: texture_2d<f32>;
@group(0) @binding(1) var emoji: texture_2d<f32>;
@group(0) @binding(2) var linear_clamp: sampler;
@group(1) @binding(0) var picture: texture_2d<f32>;

struct Instance {
    @builtin(vertex_index) corner: u32,
    @location(0) rect: vec4<f32>,
    @location(1) data: vec4<f32>,
    @location(2) clip: vec4<f32>,
    @location(3) color: vec4<f32>,
    @location(4) border_color: vec4<f32>,
    @location(5) border: f32,
    @location(6) kind: u32,
};

struct Pixel {
    @builtin(position) pos: vec4<f32>,
    @location(0) @interpolate(flat) color: vec4<f32>,
    // Where the pixel is: from the centre of the box, or in layer coordinates
    // for lines, quadrilaterals and arcs. Then its place in a texture.
    @location(1) at: vec4<f32>,
    // Half the size of the box, the border, and device pixels per layer pixel.
    @location(2) @interpolate(flat) box: vec4<f32>,
    @location(3) @interpolate(flat) radii: vec4<f32>,
    @location(4) @interpolate(flat) border_color: vec4<f32>,
    @location(5) @interpolate(flat) kind: u32,
    // As far from the centre of a box as this, on each axis, a pixel has the fill
    // alone: no edge, border or corner. Negative for what is not a box.
    @location(6) @interpolate(flat) inner: vec2<f32>,
    @location(7) @interpolate(flat) extra: vec4<f32>,
};

// The same fields, and where the pixel is on its layer, with the clip there.
struct TurnedPixel {
    @builtin(position) pos: vec4<f32>,
    @location(0) @interpolate(flat) color: vec4<f32>,
    @location(1) at: vec4<f32>,
    @location(2) @interpolate(flat) box: vec4<f32>,
    @location(3) @interpolate(flat) radii: vec4<f32>,
    @location(4) @interpolate(flat) border_color: vec4<f32>,
    @location(5) @interpolate(flat) kind: u32,
    @location(6) @interpolate(flat) inner: vec2<f32>,
    @location(7) @interpolate(flat) extra: vec4<f32>,
    @location(8) world: vec2<f32>,
    @location(9) @interpolate(flat) clip: vec4<f32>,
    // 1 when the clip cuts any of the box, and 2 more for a call that stands in depth.
    @location(10) @interpolate(flat) cuts: u32,
};

const PI: f32 = 3.14159265358979;

// The box an instance covers, in layer coordinates. Strokes, polygons and arcs
// cover their bounds and one more pixel, `px`, for the smoothed edge.
fn covered(i: Instance, px: f32) -> vec4<f32> {
    if (i.kind == 3u) {
        let pad = i.data.x + px;
        let lo = min(i.rect.xy, i.rect.zw) - pad;
        let hi = max(i.rect.xy, i.rect.zw) + pad;
        return vec4<f32>(lo, hi - lo);
    }
    if (i.kind == 4u) {
        let lo = min(min(i.rect.xy, i.rect.zw), min(i.data.xy, i.data.zw)) - px;
        let hi = max(max(i.rect.xy, i.rect.zw), max(i.data.xy, i.data.zw)) + px;
        return vec4<f32>(lo, hi - lo);
    }
    if (i.kind == 5u) {
        let r = i.rect.z + i.rect.w + px;
        return vec4<f32>(i.rect.xy - r, 2.0 * r, 2.0 * r);
    }
    let bare = i.border <= 0.0 || all(i.border_color == vec4<f32>(0.0));
    if (i.kind == 0u && bare && all(i.color == vec4<f32>(0.0))) {
        // A box that shows nothing, such as the place of a hover fill: no pixel to shade.
        return vec4<f32>(i.rect.xy, 0.0, 0.0);
    }
    return i.rect;
}

// What a pixel gets when the corner of its `box` lies at `p` of the target, `local` from the box's own.
fn placed(i: Instance, box: vec4<f32>, local: vec2<f32>, p: vec2<f32>, px: f32) -> Pixel {
    var o: Pixel;
    o.pos = vec4<f32>((p / call.target_size.xy * 2.0 - 1.0) * vec2<f32>(1.0, -1.0), 0.0, 1.0);
    o.color = i.color * call.place.w;
    o.border_color = i.border_color * call.place.w;
    if (i.kind == 9u) {
        // An inset shadow has its corners here: each is a share of the largest, `border`.
        o.border_color = i.border_color * i.border;
    }
    let side = select(call.atlas.x, call.atlas.y, i.kind == 8u);
    let share = local / max(box.zw, vec2<f32>(1e-6));
    let from_centre = select(local - 0.5 * box.zw, box.xy + local, i.kind >= 3u && i.kind <= 5u);
    let in_atlas = (i.data.xy + share * i.data.zw) * side;
    o.at = vec4<f32>(from_centre, select(in_atlas, mix(i.data.xy, i.data.zw, share), i.kind == 7u));
    o.box = vec4<f32>(0.5 * box.zw, i.border, call.target_size.z * call.place.z);
    o.radii = i.data;
    o.kind = i.kind;
    // The margin is that of `box_color`.
    let edge = max(max(max(i.data.x, i.data.y), max(i.data.z, i.data.w)), i.border);
    o.inner = select(vec2<f32>(-1.0), 0.5 * box.zw - edge - 0.6 * px, i.kind == 0u);
    o.extra = i.rect;
    if (i.kind == 11u) {
        // The pixel of the target at the corner of the blurred picture, and how many of its pixels one is wide.
        o.extra = vec4<f32>(call.atlas.zw, call.target_size.w, 0.0);
    }
    return o;
}

@vertex
fn place(i: Instance) -> Pixel {
    let corner = vec2<f32>(f32(i.corner & 1u), f32((i.corner >> 1u) & 1u));
    let zoom = call.place.z;
    let scale = call.target_size.z;
    let px = 1.0 / (scale * zoom);
    let box = covered(i, px);
    // The box is cut to the clips here, so no pixel is tested against them. A
    // pixel is inside a clip when its centre is, which is between the whole pixels nearest its edges.
    let lo = (call.place.xy + box.xy * zoom) * scale;
    let hi = (call.place.xy + (box.xy + box.zw) * zoom) * scale;
    let clip = ceil((call.place.xyxy + i.clip * zoom) * scale - 0.5);
    let first = max(clip.xy, call.bounds.xy);
    let last = max(min(clip.zw, call.bounds.zw), first);
    let whole = select(lo, hi, corner > vec2<f32>(0.0));
    let p = min(max(whole, first), last);
    return placed(i, box, corner * box.zw + (p - whole) * px, p, px);
}

// How far the point `world` of a layer in depth is from the eye, and never 0.
fn distance_at(world: vec2<f32>) -> f32 {
    let away = world.x * call.warp.x + world.y * call.warp.y + call.warp.z;
    return select(away, 1e-5, abs(away) < 1e-5);
}

// How far a device pixel reaches at the point `world` of a layer in depth, along the layer's
// x axis across an upright edge and along its y axis across a level one. A layer seen from its
// side has no such length, so it ends somewhere.
fn pixel_at(world: vec2<f32>) -> vec2<f32> {
    let away = max(distance_at(world), 1e-3);
    let at = (call.place.xy + world.x * call.turn.xy + world.y * call.turn.zw) / away;
    let along_x = (call.turn.xy - at * call.warp.x) / away;
    let along_y = (call.turn.zw - at * call.warp.y) / away;
    let area = max(abs(along_x.x * along_y.y - along_x.y * along_y.x), 1e-6);
    let pixel = vec2<f32>(length(along_y), length(along_x)) / (area * call.target_size.z);
    return min(pixel, vec2<f32>(64.0));
}

@vertex
fn place_turned(i: Instance) -> TurnedPixel {
    let corner = vec2<f32>(f32(i.corner & 1u), f32((i.corner >> 1u) & 1u));
    let zoom = call.place.z;
    let scale = call.target_size.z;
    let deep = call.warp.w > 0.0;
    var px = 1.0 / (scale * zoom);
    var reach = vec2<f32>(px);
    var box = covered(i, px);
    if (deep) {
        // How far a device pixel reaches in the layer, across the box and down it, here at this corner.
        reach = pixel_at(box.xy + corner * box.zw);
        px = max(reach.x, reach.y);
        box = covered(i, px);
    }
    // The edges do not lie along the pixels, so the smoothed half of one is
    // outside the box: half a texel of a mask, whose padding is empty, or a pixel of a shape.
    var pad = reach;
    if (i.kind == 1u || i.kind == 8u || i.kind == 10u) {
        pad = 0.5 * box.zw / max(i.data.zw, vec2<f32>(1.0));
    } else if (i.kind >= 2u && i.kind <= 5u) {
        pad = vec2<f32>(0.0);
    }
    if (any(box.zw <= vec2<f32>(0.0))) {
        pad = vec2<f32>(0.0);
    }
    let local = corner * (box.zw + 2.0 * pad) - pad;
    let world = box.xy + local;
    let turned = (world.x * call.turn.xy + world.y * call.turn.zw) * zoom;
    var v: Pixel;
    if (deep) {
        // The place over the distance from the eye. The target gets both, so that all between the corners is seen in depth too.
        let away = distance_at(world);
        v = placed(i, box, local, (call.place.xy + turned) * scale / away, px);
        v.pos = vec4<f32>(v.pos.xy * away, 0.0, away);
        // The edges are smoothed over another length at each pixel, so no pixel is known to be inside of them here.
        v.inner = vec2<f32>(-1.0);
    } else {
        v = placed(i, box, local, (call.place.xy + turned) * scale, px);
    }
    let clip = vec4<f32>(max(i.clip.xy, call.cut.xy), min(i.clip.zw, call.cut.zw));
    let cuts = any(clip.xy > box.xy - 2.0 * px) || any(clip.zw < box.xy + box.zw + 2.0 * px);
    return TurnedPixel(
        v.pos, v.color, v.at, v.box, v.radii, v.border_color, v.kind, v.inner, v.extra, world, clip, u32(cuts) + select(0u, 2u, deep)
    );
}

fn rounded_box(p: vec2<f32>, half_size: vec2<f32>, r: f32) -> f32 {
    let q = abs(p) - half_size + r;
    return length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - r;
}

// tl, tr, br, bl
fn corner_radius(p: vec2<f32>, radii: vec4<f32>) -> f32 {
    let side = select(radii.wz, radii.xy, p.y < 0.0);
    return select(side.y, side.x, p.x < 0.0);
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

// One of the four rows that a shadow is summed up from.
fn shadow_row(p: vec2<f32>, half_size: vec2<f32>, corner: f32, sigma: f32, y: f32, width: f32) -> f32 {
    return blur_along_x(p.x, p.y - y, sigma, corner, half_size) * gaussian(y, sigma) * width;
}

// p: position relative to the shape's centre, logical pixels.
fn shadow_alpha(p: vec2<f32>, half_size: vec2<f32>, corner: f32, sigma: f32) -> f32 {
    let low = p.y - half_size.y;
    let high = p.y + half_size.y;
    let first = clamp(-3.0 * sigma, low, high);
    let last = clamp(3.0 * sigma, low, high);
    let width = (last - first) / 4.0;
    let y = first + width * 0.5;
    return shadow_row(p, half_size, corner, sigma, y, width)
        + shadow_row(p, half_size, corner, sigma, y + width, width)
        + shadow_row(p, half_size, corner, sigma, y + 2.0 * width, width)
        + shadow_row(p, half_size, corner, sigma, y + 3.0 * width, width);
}

// A shadow inside the box: what the box has outside its hole, which is the box
// moved by the offset (radii.xy) and shrunk by the spread (radii.z), blurred by radii.w.
// How much of the shadow's colour the pixel has.
fn inset_shadow(v: Pixel) -> f32 {
    let half_size = v.box.xy;
    let scale = v.box.w;
    let p = v.at.xy;
    let inside = saturate(0.5 - rounded_box(p, half_size, corner_radius(p, v.border_color)) * scale);
    let half_hole = half_size - v.radii.z;
    let least = min(half_hole.x, half_hole.y);
    if (least <= 0.0) {
        return inside;
    }
    let q = p - v.radii.xy;
    // A square corner stays square, also when a negative spread grows the hole.
    let r = corner_radius(q, v.border_color);
    let corner = select(0.0, clamp(r - v.radii.z, 0.0, least), r > 0.0);
    if (v.radii.w <= 0.0) {
        // The part of the box's own coverage that the hole leaves, so an edge they share shows nothing.
        let hole = saturate(0.5 - rounded_box(q, half_hole, corner) * scale);
        return inside - min(inside, hole);
    }
    let sigma = max(v.radii.w * 0.5, 0.5 / scale);
    return inside * (1.0 - saturate(shadow_alpha(q, half_hole, corner, sigma)));
}

// The distance outside of a line, in layer pixels.
fn outside_line(v: Pixel) -> f32 {
    let a = v.extra.xy;
    let ba = v.extra.zw - a;
    let pa = v.at.xy - a;
    let h = saturate(dot(pa, ba) / max(dot(ba, ba), 1e-6));
    return length(pa - ba * h) - v.radii.x;
}

// The distance outside of the edge from `a` to `b` of a quadrilateral that runs
// around as `side` says, or `before` when that is more or the edge has no length.
fn outside_edge(p: vec2<f32>, a: vec2<f32>, b: vec2<f32>, side: f32, before: f32) -> f32 {
    let e = b - a;
    let len = length(e);
    let q = p - a;
    var beyond = -side * (e.x * q.y - e.y * q.x) / max(len, 1e-5);
    // Vertical edges are cut hard so that neighbours share them without a seam.
    if (abs(e.x) < 1e-4) {
        beyond = select(-1e9, 1e9, beyond > 0.0);
    }
    return select(max(before, beyond), before, len < 1e-5);
}

// The distance outside of a quadrilateral, in layer pixels.
fn outside_poly(v: Pixel) -> f32 {
    let a = v.extra.xy;
    let b = v.extra.zw;
    let c = v.radii.xy;
    let d = v.radii.zw;
    let area = (a.x * b.y - a.y * b.x) + (b.x * c.y - b.y * c.x) + (c.x * d.y - c.y * d.x) + (d.x * a.y - d.y * a.x);
    let side = select(-1.0, 1.0, area >= 0.0);
    let p = v.at.xy;
    let ab = outside_edge(p, a, b, side, -1e9);
    let bc = outside_edge(p, b, c, side, ab);
    return outside_edge(p, d, a, side, outside_edge(p, c, d, side, bc));
}

// The distance outside of an arc, in layer pixels.
fn outside_arc(v: Pixel) -> f32 {
    let q = v.at.xy - v.extra.xy;
    let len = length(q);
    let ring = abs(len - v.extra.z) - v.extra.w;
    var t = atan2(q.x, -q.y) - v.radii.x;
    t = t - 2.0 * PI * floor(t / (2.0 * PI));
    let sweep = v.radii.y;
    let edge = select(min(t - sweep, 2.0 * PI - t), -min(t, sweep - t), t <= sweep);
    return max(ring, edge * len);
}

// A box: its fill, its border and its corners.
fn box_color(v: Pixel) -> vec4<f32> {
    let p = v.at.xy;
    let half_size = v.box.xy;
    let border = v.box.z;
    let scale = v.box.w;
    let r = corner_radius(p, v.radii);
    let d = rounded_box(p, half_size, r) * scale;
    // Well inside the coverage is 1. The margin past -0.5 keeps rounding from putting it below 1.
    let coverage = select(saturate(0.5 - d), 1.0, d <= -0.6);
    var color = v.color;
    if (border > 0.0) {
        let di = rounded_box(p, half_size - border, max(r - border, 0.0)) * scale;
        // Well inside the inner edge the border adds nothing.
        let in_border = select(saturate(0.5 + di), 0.0, d <= -0.6 && di <= -0.6);
        color = mix(v.color, v.border_color, in_border);
    }
    return color * coverage;
}

// The gradient line is as long as CSS's: it runs through the centre along dir.
fn gradient_color(v: Pixel) -> vec4<f32> {
    let dir = vec2<f32>(sin(v.box.z), -cos(v.box.z));
    let len = abs(2.0 * v.box.x * dir.x) + abs(2.0 * v.box.y * dir.y);
    let t = saturate(dot(v.at.xy, dir) / max(len, 1e-4) + 0.5);
    return mix(v.color, v.border_color, t);
}

// How much of the pixel a box with rounded corners covers.
fn box_coverage(v: Pixel) -> f32 {
    return saturate(0.5 - rounded_box(v.at.xy, v.box.xy, corner_radius(v.at.xy, v.radii)) * v.box.w);
}

// The box is the instance less its 1.5 sigma padding; sigma is half the blur radius.
fn outer_shadow(v: Pixel) -> f32 {
    let half_shape = v.box.xy - 1.5 * v.box.z;
    let sigma = max(v.box.z * 0.5, 0.5 / v.box.w);
    let corner = min(corner_radius(v.at.xy, v.radii), min(half_shape.x, half_shape.y));
    return shadow_alpha(v.at.xy, half_shape, corner, sigma);
}

// The colour of a pixel of an instance. Textures are read linearly, so that what a
// transform scales stays smooth: at zoom 1 a glyph reads whole texels.
fn shade(v: Pixel) -> vec4<f32> {
    if (has(0u) && all(abs(v.at.xy) <= v.inner)) {
        // Most of a page is the inside of boxes.
        return v.color;
    }
    if (has(0u) && v.kind == 0u) {
        return box_color(v);
    }
    if (has(1u) && v.kind == 1u) {
        return v.color * textureSampleLevel(masks, linear_clamp, v.at.zw, 0.0).r;
    }
    if (has(2u) && v.kind == 2u) {
        return v.color * outer_shadow(v);
    }
    if (has(8u) && v.kind == 8u) {
        // An emoji: its premultiplied colours, faded by the alpha of the text colour and the opacity.
        return textureSampleLevel(emoji, linear_clamp, v.at.zw, 0.0) * v.color.a;
    }
    if (has(7u) && v.kind == 7u) {
        // The image fills the box, cut to the rounded corner, or has a round hole in its middle.
        let outside = select(rounded_box(v.at.xy, v.box.xy, v.box.z), -v.box.z - length(v.at.xy), v.box.z < 0.0);
        let coverage = saturate(0.5 - outside * v.box.w);
        return textureSampleLevel(picture, linear_clamp, v.at.zw, 0.0) * (coverage * v.color.a);
    }
    if (has(6u) && v.kind == 6u) {
        return gradient_color(v) * box_coverage(v);
    }
    if (has(10u) && v.kind == 10u) {
        // A letter whose colour is that of a gradient over its box.
        return gradient_color(v) * textureSampleLevel(masks, linear_clamp, v.at.zw, 0.0).r;
    }
    if (has(11u) && v.kind == 11u) {
        // What is behind the box, blurred.
        let from_corner = (v.pos.xy - v.extra.xy) * v.extra.z;
        let blurred = textureSampleLevel(picture, linear_clamp, from_corner / vec2<f32>(textureDimensions(picture)), 0.0);
        return blurred * (box_coverage(v) * v.color.a);
    }
    if (has(9u) && v.kind == 9u) {
        return v.color * inset_shadow(v);
    }
    if (has(3u) && v.kind == 3u) {
        return v.color * saturate(0.5 - outside_line(v) * v.box.w);
    }
    if (has(4u) && v.kind == 4u) {
        return v.color * saturate(0.5 - outside_poly(v) * v.box.w);
    }
    if (has(5u) && v.kind == 5u) {
        return v.color * saturate(0.5 - outside_arc(v) * v.box.w);
    }
    return vec4<f32>(0.0);
}

// How many device pixels one pixel of a layer in depth is, across the edge nearest to `v`. A step to
// the next pixel to the right is `right` in the layer, and one down is `down`.
fn pixels_across(v: TurnedPixel, right: vec2<f32>, down: vec2<f32>) -> f32 {
    if (v.kind >= 3u && v.kind <= 5u) {
        // The edge of a line, a quadrilateral or an arc may run any way, so this is the mean.
        return 1.0 / sqrt(max(abs(right.x * down.y - right.y * down.x), 1e-9));
    }
    var r = corner_radius(v.at.xy, v.radii);
    if (v.kind == 7u) {
        r = v.box.z;
    } else if (v.kind == 9u) {
        r = corner_radius(v.at.xy, v.border_color);
    }
    let q = abs(v.at.xy) - v.box.xy + r;
    var across = select(vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), q.x > q.y);
    if (q.x > 0.0 && q.y > 0.0) {
        across = normalize(q);
    }
    across = across * select(vec2<f32>(-1.0), vec2<f32>(1.0), v.at.xy >= vec2<f32>(0.0));
    return 1.0 / max(length(vec2<f32>(dot(across, right), dot(across, down))), 1e-6);
}

// How much of the pixel the clip of a turned call leaves. On each axis that is no
// more than the clip is wide, as the two smoothed edges of a thin one would leave half.
// `scale` is how many device pixels one pixel of the layer is on each axis.
fn cut_coverage(v: TurnedPixel, scale: vec2<f32>) -> f32 {
    let inside = min(v.world - v.clip.xy, v.clip.zw - v.world) * scale;
    let wide = max((v.clip.zw - v.clip.xy) * scale, vec2<f32>(0.0));
    let left = min(saturate(0.5 + inside), wide);
    return left.x * left.y;
}

@fragment
fn shape(v: Pixel) -> @location(0) vec4<f32> {
    return shade(v);
}

@fragment
fn shape_turned(v: TurnedPixel) -> @location(0) vec4<f32> {
    // What a step to the next pixel is in the layer and in the texture. Asked for before any branch.
    let right = vec4<f32>(dpdx(v.world), dpdx(v.at.zw));
    let down = vec4<f32>(dpdy(v.world), dpdy(v.at.zw));
    var p = Pixel(v.pos, v.color, v.at, v.box, v.radii, v.border_color, v.kind, v.inner, v.extra);
    var scale = vec2<f32>(v.box.w);
    var by = vec2<f32>(0.0);
    var places = 1;
    if (v.cuts >= 2u) {
        p.box.w = pixels_across(v, right.xy, down.xy);
        let step = vec2<f32>(length(vec2<f32>(right.x, down.x)), length(vec2<f32>(right.y, down.y)));
        scale = 1.0 / max(step, vec2<f32>(1e-6));
        if (v.kind == 1u || v.kind == 7u || v.kind == 8u || v.kind == 10u) {
            // The texture is drawn smaller the further away it is, so more than one place of it is read for a pixel.
            places = 4;
            by = vec2<f32>(0.125, 0.375);
        }
    }
    // A loop, so that the shader holds `shade` once.
    var color = vec4<f32>(0.0);
    for (var k = 0; k < places; k++) {
        p.at = vec4<f32>(v.at.xy, v.at.zw + by.x * right.zw + by.y * down.zw);
        color += shade(p);
        by = vec2<f32>(by.y, -by.x);
    }
    color /= f32(places);
    if ((v.cuts & 1u) == 0u) {
        return color;
    }
    return color * cut_coverage(v, scale);
}

// A step of a blur, which writes the pixels at the corner of its target. Its numbers lie where those of a call do:
// see `StepNumbers` in organza-shell's blur.rs.
struct StepPixel {
    @builtin(position) pos: vec4<f32>,
    // The size of the part that is read, how many of its pixels one written is wide, and how many pairs there are.
    @location(0) @interpolate(flat) read: vec4<f32>,
    // The axis, and the weight of the middle.
    @location(1) @interpolate(flat) axis: vec4<f32>,
    // How far from the middle the two places of a pair are, and the weight of each.
    @location(2) @interpolate(flat) pairs_1: vec4<f32>,
    @location(3) @interpolate(flat) pairs_2: vec4<f32>,
    @location(4) @interpolate(flat) pairs_3: vec4<f32>,
};

@vertex
fn place_step(@builtin(vertex_index) corner: u32) -> StepPixel {
    // One triangle, whose half with the square corner is the target.
    let at = vec2<f32>(f32(corner & 1u), f32((corner >> 1u) & 1u)) * 4.0 - 1.0;
    return StepPixel(vec4<f32>(at, 0.0, 1.0), call.place, call.bounds, call.cut, call.turn, call.warp);
}

// The picture that is read, at the pixel `p` of it. Past its edges it goes on as in a mirror.
fn read_at(v: StepPixel, p: vec2<f32>) -> vec4<f32> {
    let size = v.read.xy;
    let inside = clamp(size - abs(size - abs(p)), vec2<f32>(0.5), size - 0.5);
    return textureSampleLevel(picture, linear_clamp, inside / vec2<f32>(textureDimensions(picture)), 0.0);
}

fn read_pair(v: StepPixel, p: vec2<f32>, pair: vec2<f32>) -> vec4<f32> {
    let off = v.axis.xy * pair.x;
    return (read_at(v, p + off) + read_at(v, p - off)) * pair.y;
}

@fragment
fn blur_step(v: StepPixel) -> @location(0) vec4<f32> {
    let p = v.pos.xy * v.read.z;
    var color = read_at(v, p) * v.axis.z;
    if (v.read.w > 0.0) {
        color += read_pair(v, p, v.pairs_1.xy) + read_pair(v, p, v.pairs_1.zw);
    }
    if (v.read.w > 2.0) {
        color += read_pair(v, p, v.pairs_2.xy) + read_pair(v, p, v.pairs_2.zw);
    }
    if (v.read.w > 4.0) {
        color += read_pair(v, p, v.pairs_3.xy) + read_pair(v, p, v.pairs_3.zw);
    }
    return color;
}
