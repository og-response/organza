struct Fill {
    @builtin(position) pos: vec4<f32>,
    @location(0) at: vec2<f32>,
    @location(1) @interpolate(flat) box: vec4<f32>,
    @location(2) @interpolate(flat) moment: vec4<f32>,
    @location(3) @interpolate(flat) params: vec4<f32>,
    @location(4) @interpolate(flat) color0_: vec4<f32>,
    @location(5) @interpolate(flat) color1_: vec4<f32>,
    @location(6) @interpolate(flat) color2_: vec4<f32>,
    @location(7) @interpolate(flat) color3_: vec4<f32>,
    @location(8) @interpolate(flat) cut: vec4<f32>,
    @location(9) @interpolate(flat) opacity: f32,
}

const PI: f32 = 3.1415927f;
const TAU: f32 = 6.2831855f;

fn unit(f_1: Fill) -> f32 {
    return (sqrt(max((f_1.box.x * f_1.box.y), 1f)) * max(f_1.params.x, 0.01f));
}

fn middle(f_2: Fill) -> vec2<f32> {
    let _e7 = unit(f_2);
    return ((f_2.at - (0.5f * f_2.box.xy)) / vec2(_e7));
}

fn pointer(f_3: Fill) -> vec2<f32> {
    let _e8 = unit(f_3);
    return ((f_3.moment.yz - (0.5f * f_3.box.xy)) / vec2(_e8));
}

fn stirred(cell: vec2<f32>) -> u32 {
    var bits: u32;

    let at = vec2<u32>(vec2<i32>(cell));
    bits = (((at.x * 2748931179u) + (at.y * 1603150295u)) + 745650255u);
    let _e13 = bits;
    let _e14 = bits;
    bits = ((_e13 ^ (_e14 >> 15u)) * 3786707837u);
    let _e20 = bits;
    let _e21 = bits;
    bits = ((_e20 ^ (_e21 >> 13u)) * 2043007651u);
    let _e27 = bits;
    let _e28 = bits;
    return (_e27 ^ (_e28 >> 16u));
}

fn chance(cell_1: vec2<f32>) -> f32 {
    let _e1 = stirred(cell_1);
    return (f32((_e1 >> 8u)) / 16777216f);
}

fn chances(cell_2: vec2<f32>) -> vec2<f32> {
    let _e1 = stirred(cell_2);
    return (vec2<f32>(f32((_e1 & 65535u)), f32((_e1 >> 16u))) / vec2(65536f));
}

fn slope(cell_3: vec2<f32>, from_corner: vec2<f32>) -> f32 {
    let _e2 = chance(cell_3);
    let angle = (_e2 * TAU);
    return dot(vec2<f32>(cos(angle), sin(angle)), from_corner);
}

fn noise(p: vec2<f32>) -> f32 {
    let cell_4 = floor(p);
    let q = (p - cell_4);
    let w = (((q * q) * q) * ((q * ((q * 6f) - vec2(15f))) + vec2(10f)));
    let _e15 = slope(cell_4, q);
    let _e24 = slope((cell_4 + vec2<f32>(1f, 0f)), (q - vec2<f32>(1f, 0f)));
    let top = mix(_e15, _e24, w.x);
    let _e35 = slope((cell_4 + vec2<f32>(0f, 1f)), (q - vec2<f32>(0f, 1f)));
    let _e42 = slope((cell_4 + vec2(1f)), (q - vec2(1f)));
    let low = mix(_e35, _e42, w.x);
    return (mix(top, low, w.y) * 1.5f);
}

fn coverage(f_4: Fill, right: vec2<f32>, down: vec2<f32>) -> f32 {
    var across_edge: f32;
    var on_axis: vec2<f32>;
    var across: vec2<f32>;
    var local: bool;

    let half = (0.5f * f_4.box.xy);
    let q_1 = ((abs((f_4.at - half)) - half) + vec2(f_4.box.z));
    let edge = ((length(max(q_1, vec2(0f))) + min(max(q_1.x, q_1.y), 0f)) - f_4.box.z);
    across_edge = f_4.box.w;
    on_axis = f_4.box.ww;
    if (f_4.box.w <= 0f) {
        across = select(vec2<f32>(0f, 1f), vec2<f32>(1f, 0f), (q_1.x > q_1.y));
        if (q_1.x > 0f) {
            local = (q_1.y > 0f);
        } else {
            local = false;
        }
        let _e58 = local;
        if _e58 {
            across = normalize(q_1);
        }
        let _e60 = across;
        across = (_e60 * select(vec2(-1f), vec2(1f), (f_4.at >= half)));
        let _e69 = across;
        let _e71 = across;
        across_edge = (1f / max(length(vec2<f32>(dot(_e69, right), dot(_e71, down))), 0.000001f));
        on_axis = (vec2(1f) / max(vec2<f32>(length(vec2<f32>(right.x, down.x)), length(vec2<f32>(right.y, down.y))), vec2(0.000001f)));
    }
    let _e103 = on_axis;
    let cut = saturate(((min((f_4.at - f_4.cut.xy), (f_4.cut.zw - f_4.at)) * _e103) + vec2(0.5f)));
    let _e109 = across_edge;
    return ((saturate((0.5f - (edge * _e109))) * cut.x) * cut.y);
}

fn paint(f_5: Fill) -> vec4<f32> {
    var p_1: vec2<f32>;

    let t = (f_5.moment.x * 0.32f);
    let _e5 = middle(f_5);
    p_1 = _e5;
    let _e7 = p_1;
    let _e8 = pointer(f_5);
    let apart = (_e7 - _e8);
    let _e10 = p_1;
    p_1 = (_e10 + (((apart * exp((-(dot(apart, apart)) * 9f))) * 0.55f) * f_5.moment.w));
    let _e23 = p_1;
    let _e31 = noise(((_e23 * 1.35f) + vec2<f32>((t * 0.5f), 3f)));
    let _e32 = p_1;
    let _e41 = noise(((_e32 * 1.35f) + vec2<f32>(7f, (-(t) * 0.45f))));
    let slow = vec2<f32>(_e31, _e41);
    let _e43 = p_1;
    let q_2 = (_e43 + ((slow * 0.75f) * f_5.params.y));
    let _e58 = noise(((q_2 * 2.1f) + vec2<f32>((-(t) * 0.6f), 11f)));
    let _e66 = noise(((q_2 * 2.1f) + vec2<f32>(5f, (t * 0.7f))));
    let fine = vec2<f32>(_e58, _e66);
    let r = (q_2 + ((fine * 0.26f) * f_5.params.y));
    let sharp = (4.6f * max(f_5.params.w, 0.05f));
    let a = (r - vec2<f32>((0.46f * cos((t * 0.9f))), (0.34f * sin((t * 1.1f)))));
    let b = (r - vec2<f32>((0.5f * cos(((t * 0.7f) + 2.2f))), (0.36f * sin(((t * 0.8f) + 1.4f)))));
    let c = (r - vec2<f32>((0.48f * cos(((t * 0.8f) + 4.1f))), (0.38f * sin(((t * 1f) + 3.6f)))));
    let d = (r - vec2<f32>((0.4f * sin(((t * 0.6f) + 0.6f))), (0.42f * cos(((t * 0.9f) + 5.2f)))));
    let w_1 = exp(((-(sharp) * vec4<f32>(dot(a, a), dot(b, b), dot(c, c), dot(d, d))) * 1.6f));
    let sum = (((w_1.x + w_1.y) + w_1.z) + w_1.w);
    let rgb = ((((((f_5.color0_.xyz * f_5.color0_.xyz) * w_1.x) + ((f_5.color1_.xyz * f_5.color1_.xyz) * w_1.y)) + ((f_5.color2_.xyz * f_5.color2_.xyz) * w_1.z)) + ((f_5.color3_.xyz * f_5.color3_.xyz) * w_1.w)) / vec3(sum));
    let alpha = (((((f_5.color0_.w * w_1.x) + (f_5.color1_.w * w_1.y)) + (f_5.color2_.w * w_1.z)) + (f_5.color3_.w * w_1.w)) / sum);
    let _e219 = noise((((r * 1.6f) + vec2(21f)) + vec2((t * 0.3f))));
    let thick = (0.5f + (0.5f * _e219));
    return vec4<f32>((sqrt(rgb) * (0.84f + (0.26f * thick))), alpha);
}

@fragment 
fn fill(told: Fill) -> @location(0) vec4<f32> {
    var f: Fill;

    let right_1 = dpdx(told.at);
    let down_1 = dpdy(told.at);
    let _e5 = coverage(told, right_1, down_1);
    let covered = (_e5 * told.opacity);
    f = told;
    if (told.box.w <= 0f) {
        f.box.w = (1f / sqrt(max(abs(((right_1.x * down_1.y) - (right_1.y * down_1.x))), 0.000000001f)));
    }
    let _e28 = f;
    let _e29 = paint(_e28);
    let _e31 = f.pos;
    let _e34 = chances(floor(_e31.xy));
    let bright = dot(_e29.xyz, vec3<f32>(0.3f, 0.59f, 0.11f));
    let _e48 = f.params.z;
    let grain = ((((_e34.x + _e34.y) - 1f) * _e48) * (0.12f + (bright * (1f - bright))));
    let rgb_1 = saturate(((_e29.xyz + vec3(grain)) + vec3(((_e34.x - 0.5f) / 255f))));
    let alpha_1 = (saturate(_e29.w) * covered);
    return vec4<f32>((rgb_1 * alpha_1), alpha_1);
}
