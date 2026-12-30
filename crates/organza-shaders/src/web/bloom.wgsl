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

fn chance(cell: vec2<f32>) -> f32 {
    var p: vec3<f32>;

    p = fract((cell.xyx * vec3<f32>(0.1031f, 0.103f, 0.0973f)));
    let _e9 = p;
    let _e10 = p;
    let _e11 = p;
    p = (_e9 + vec3(dot(_e10, (_e11.yzx + vec3(33.33f)))));
    let _e20 = p.x;
    let _e22 = p.y;
    let _e25 = p.z;
    return fract(((_e20 + _e22) * _e25));
}

fn chances(cell_1: vec2<f32>) -> vec2<f32> {
    var p_1: vec3<f32>;

    p_1 = fract((cell_1.xyx * vec3<f32>(0.1031f, 0.103f, 0.0973f)));
    let _e9 = p_1;
    let _e10 = p_1;
    let _e11 = p_1;
    p_1 = (_e9 + vec3(dot(_e10, (_e11.yzx + vec3(33.33f)))));
    let _e19 = p_1;
    let _e21 = p_1;
    let _e24 = p_1;
    return fract(((_e19.xx + _e21.yz) * _e24.zy));
}

fn slope(cell_2: vec2<f32>, from_corner: vec2<f32>) -> f32 {
    let _e2 = chance(cell_2);
    let angle = (_e2 * TAU);
    return dot(vec2<f32>(cos(angle), sin(angle)), from_corner);
}

fn noise(p_2: vec2<f32>) -> f32 {
    let cell_3 = floor(p_2);
    let q = (p_2 - cell_3);
    let w = (((q * q) * q) * ((q * ((q * 6f) - vec2(15f))) + vec2(10f)));
    let _e15 = slope(cell_3, q);
    let _e24 = slope((cell_3 + vec2<f32>(1f, 0f)), (q - vec2<f32>(1f, 0f)));
    let top = mix(_e15, _e24, w.x);
    let _e35 = slope((cell_3 + vec2<f32>(0f, 1f)), (q - vec2<f32>(0f, 1f)));
    let _e42 = slope((cell_3 + vec2(1f)), (q - vec2(1f)));
    let low = mix(_e35, _e42, w.x);
    return (mix(top, low, w.y) * 1.5f);
}

fn coverage(f_4: Fill) -> f32 {
    let half = (0.5f * f_4.box.xy);
    let q_1 = ((abs((f_4.at - half)) - half) + vec2(f_4.box.z));
    let edge = ((length(max(q_1, vec2(0f))) + min(max(q_1.x, q_1.y), 0f)) - f_4.box.z);
    let cut = saturate(((min((f_4.at - f_4.cut.xy), (f_4.cut.zw - f_4.at)) * f_4.box.w) + vec2(0.5f)));
    return ((saturate((0.5f - (edge * f_4.box.w))) * cut.x) * cut.y);
}

fn paint(f_5: Fill) -> vec4<f32> {
    var p_3: vec2<f32>;

    let t = (f_5.moment.x * 0.32f);
    let _e5 = middle(f_5);
    p_3 = _e5;
    let _e7 = p_3;
    let _e8 = pointer(f_5);
    let apart = (_e7 - _e8);
    let _e10 = p_3;
    p_3 = (_e10 + (((apart * exp((-(dot(apart, apart)) * 9f))) * 0.55f) * f_5.moment.w));
    let _e23 = p_3;
    let _e31 = noise(((_e23 * 1.35f) + vec2<f32>((t * 0.5f), 3f)));
    let _e32 = p_3;
    let _e41 = noise(((_e32 * 1.35f) + vec2<f32>(7f, (-(t) * 0.45f))));
    let slow = vec2<f32>(_e31, _e41);
    let _e43 = p_3;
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
fn fill(f: Fill) -> @location(0) vec4<f32> {
    let _e1 = coverage(f);
    let covered = (_e1 * f.opacity);
    let _e4 = paint(f);
    let _e8 = chances(floor(f.pos.xy));
    let bright = dot(_e4.xyz, vec3<f32>(0.3f, 0.59f, 0.11f));
    let grain = ((((_e8.x + _e8.y) - 1f) * f.params.z) * (0.12f + (bright * (1f - bright))));
    let rgb_1 = saturate(((_e4.xyz + vec3(grain)) + vec3(((_e8.x - 0.5f) / 255f))));
    let alpha_1 = (saturate(_e4.w) * covered);
    return vec4<f32>((rgb_1 * alpha_1), alpha_1);
}
