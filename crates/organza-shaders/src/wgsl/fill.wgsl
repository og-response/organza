// What every shader here begins with: what it is told of its pixel, and how its colour gets into the box. The code of a
// shader follows, with `paint`, which gives the colour of a pixel with straight alpha. A test makes the code for each
// system from the two.

struct Fill {
    @builtin(position) pos: vec4<f32>,
    // Where the pixel is, from the corner of the box, in its own pixels.
    @location(0) at: vec2<f32>,
    // The size of the box, its corner radius, and device pixels per pixel of the box. The last one is 0
    // for a box that stands in depth, where it differs, until `fill` puts that of the pixel there.
    @location(1) @interpolate(flat) box: vec4<f32>,
    // The time in seconds, the pointer in the box, and how near that is, from 0 to 1.
    @location(2) @interpolate(flat) moment: vec4<f32>,
    // The scale, the strength, the grain and the detail.
    @location(3) @interpolate(flat) params: vec4<f32>,
    @location(4) @interpolate(flat) color0: vec4<f32>,
    @location(5) @interpolate(flat) color1: vec4<f32>,
    @location(6) @interpolate(flat) color2: vec4<f32>,
    @location(7) @interpolate(flat) color3: vec4<f32>,
    // What the box is cut to, as the corners of that.
    @location(8) @interpolate(flat) cut: vec4<f32>,
    @location(9) @interpolate(flat) opacity: f32,
};

const PI: f32 = 3.14159265;
const TAU: f32 = 6.2831853;

// How many pixels of the box the unit of a pattern is, so that a large box and a small one show about as much of it.
fn unit(f: Fill) -> f32 {
    return sqrt(max(f.box.x * f.box.y, 1.0)) * max(f.params.x, 0.01);
}

// Where the pixel is from the middle of the box, in units.
fn middle(f: Fill) -> vec2<f32> {
    return (f.at - 0.5 * f.box.xy) / unit(f);
}

// The pointer in the same place.
fn pointer(f: Fill) -> vec2<f32> {
    return (f.moment.yz - 0.5 * f.box.xy) / unit(f);
}

fn turned(p: vec2<f32>, angle: f32) -> vec2<f32> {
    let s = sin(angle);
    let c = cos(angle);
    return vec2<f32>(p.x * c - p.y * s, p.x * s + p.y * c);
}

// The bits of a cell, stirred: each round spreads the low bits by a product and folds the high ones back. The factors are
// odd numbers with no pattern, and mean nothing.
fn stirred(cell: vec2<f32>) -> u32 {
    let at = vec2<u32>(vec2<i32>(cell));
    var bits = at.x * 0xa3d95c6bu + at.y * 0x5f8e21d7u + 0x2c71b84fu;
    bits = (bits ^ (bits >> 15u)) * 0xe1b4937du;
    bits = (bits ^ (bits >> 13u)) * 0x79c5d2a3u;
    return bits ^ (bits >> 16u);
}

// A number from 0 to 1 for a cell, without a pattern. The cells are whole numbers.
fn chance(cell: vec2<f32>) -> f32 {
    return f32(stirred(cell) >> 8u) / 16777216.0;
}

// Two of them, each from a half of the bits.
fn chances(cell: vec2<f32>) -> vec2<f32> {
    let bits = stirred(cell);
    return vec2<f32>(f32(bits & 0xffffu), f32(bits >> 16u)) / 65536.0;
}

// Smooth noise from -1 to 1: a slope in a chance direction at each corner of a cell.
fn slope(cell: vec2<f32>, from_corner: vec2<f32>) -> f32 {
    let angle = chance(cell) * TAU;
    return dot(vec2<f32>(cos(angle), sin(angle)), from_corner);
}

fn noise(p: vec2<f32>) -> f32 {
    let cell = floor(p);
    let q = p - cell;
    let w = q * q * q * (q * (q * 6.0 - 15.0) + 10.0);
    let top = mix(slope(cell, q), slope(cell + vec2<f32>(1.0, 0.0), q - vec2<f32>(1.0, 0.0)), w.x);
    let low = mix(slope(cell + vec2<f32>(0.0, 1.0), q - vec2<f32>(0.0, 1.0)), slope(cell + 1.0, q - 1.0), w.x);
    return mix(top, low, w.y) * 1.5;
}

// Three layers of noise, each finer.
fn cloud(p: vec2<f32>) -> f32 {
    let q = turned(p, 0.6) * 2.03 + 17.1;
    let r = turned(q, 0.6) * 2.01 + 9.7;
    return noise(p) * 0.57 + noise(q) * 0.285 + noise(r) * 0.145;
}

// Between two colours, as light mixes: the middle of red and green is yellow and not brown.
fn blend(a: vec4<f32>, b: vec4<f32>, t: f32) -> vec4<f32> {
    let w = saturate(t);
    return vec4<f32>(sqrt(mix(a.rgb * a.rgb, b.rgb * b.rgb, w)), mix(a.a, b.a, w));
}

// The four colours, one after the other, from 0 to 1.
fn palette(f: Fill, t: f32) -> vec4<f32> {
    let at = saturate(t) * 3.0;
    let first = blend(f.color0, f.color1, smoothstep(0.0, 1.0, at));
    let second = blend(first, f.color2, smoothstep(1.0, 2.0, at));
    return blend(second, f.color3, smoothstep(2.0, 3.0, at));
}

// Light on a colour: the brighter it gets, the less it grows, so nothing burns out at once.
fn lit(base: vec3<f32>, light: vec3<f32>) -> vec3<f32> {
    return 1.0 - (1.0 - saturate(base)) * exp(-light);
}

// How much of the pixel the box has: its rounded corners, and its cut. A step to the next pixel to the right is `right`
// in the box, and one down is `down`.
fn coverage(f: Fill, right: vec2<f32>, down: vec2<f32>) -> f32 {
    let half = 0.5 * f.box.xy;
    let q = abs(f.at - half) - half + f.box.z;
    let edge = length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - f.box.z;
    var across_edge = f.box.w;
    var on_axis = f.box.ww;
    if (f.box.w <= 0.0) {
        // In depth a pixel is as wide as this across the nearest edge, and along each axis.
        var across = select(vec2<f32>(0.0, 1.0), vec2<f32>(1.0, 0.0), q.x > q.y);
        if (q.x > 0.0 && q.y > 0.0) {
            across = normalize(q);
        }
        across = across * select(vec2<f32>(-1.0), vec2<f32>(1.0), f.at >= half);
        across_edge = 1.0 / max(length(vec2<f32>(dot(across, right), dot(across, down))), 1e-6);
        on_axis = 1.0 / max(vec2<f32>(length(vec2<f32>(right.x, down.x)), length(vec2<f32>(right.y, down.y))), vec2<f32>(1e-6));
    }
    let cut = saturate(min(f.at - f.cut.xy, f.cut.zw - f.at) * on_axis + 0.5);
    return saturate(0.5 - edge * across_edge) * cut.x * cut.y;
}

@fragment
fn fill(told: Fill) -> @location(0) vec4<f32> {
    // Asked for before any branch.
    let right = dpdx(told.at);
    let down = dpdy(told.at);
    let covered = coverage(told, right, down) * told.opacity;
    var f = told;
    if (told.box.w <= 0.0) {
        f.box.w = 1.0 / sqrt(max(abs(right.x * down.y - right.y * down.x), 1e-9));
    }
    let color = paint(f);
    // The grain is film's, strongest in the middle tones. Half a step of noise hides the steps of a slow gradient.
    let speck = chances(floor(f.pos.xy));
    let bright = dot(color.rgb, vec3<f32>(0.3, 0.59, 0.11));
    let grain = (speck.x + speck.y - 1.0) * f.params.z * (0.12 + bright * (1.0 - bright));
    let rgb = saturate(color.rgb + grain + (speck.x - 0.5) / 255.0);
    let alpha = saturate(color.a) * covered;
    return vec4<f32>(rgb * alpha, alpha);
}
