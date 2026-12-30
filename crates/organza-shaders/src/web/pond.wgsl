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

fn blend(a: vec4<f32>, b: vec4<f32>, t: f32) -> vec4<f32> {
    let w_1 = saturate(t);
    return vec4<f32>(sqrt(mix((a.xyz * a.xyz), (b.xyz * b.xyz), w_1)), mix(a.w, b.w, w_1));
}

fn lit(base: vec3<f32>, light: vec3<f32>) -> vec3<f32> {
    return (vec3(1f) - ((vec3(1f) - saturate(base)) * exp(-(light))));
}

fn coverage(f_1: Fill) -> f32 {
    let half = (0.5f * f_1.box.xy);
    let q_1 = ((abs((f_1.at - half)) - half) + vec2(f_1.box.z));
    let edge = ((length(max(q_1, vec2(0f))) + min(max(q_1.x, q_1.y), 0f)) - f_1.box.z);
    let cut = saturate(((min((f_1.at - f_1.cut.xy), (f_1.cut.zw - f_1.at)) * f_1.box.w) + vec2(0.5f)));
    return ((saturate((0.5f - (edge * f_1.box.w))) * cut.x) * cut.y);
}

fn swell(p_3: vec2<f32>, t_1: f32) -> f32 {
    let _e15 = noise(((p_3 * 1.4f) + vec2((t_1 * 0.12f))));
    let one = sin(((dot(p_3, vec2<f32>(4.1f, 2.3f)) - (t_1 * 1.3f)) + (1.6f * _e15)));
    let _e36 = noise((((p_3 * 1.1f) - vec2((t_1 * 0.1f))) + vec2(5f)));
    let two = sin(((dot(p_3, vec2<f32>(-2.7f, 4.9f)) - (t_1 * 0.9f)) + (1.2f * _e36)));
    let ring = sin(((length((p_3 - vec2<f32>(0.35f, -0.25f))) * 9f) - (t_1 * 1.7f)));
    return (((((one * 0.45f) + (two * 0.35f)) + (ring * 0.2f)) * 0.5f) + 0.5f);
}

fn paint(f_2: Fill) -> vec4<f32> {
    var h: f32;

    let step_ = ((22f * max(f_2.params.w, 0.2f)) * max(f_2.params.x, 0.05f));
    let start = ((0.5f * f_2.box.xy) - vec2((0.5f * step_)));
    let cell_4 = round(((f_2.at - start) / vec2(step_)));
    let centre = (start + (cell_4 * step_));
    let size = sqrt((f_2.box.x * f_2.box.y));
    let p_4 = ((centre - (0.5f * f_2.box.xy)) / vec2(size));
    let _e42 = swell(p_4, f_2.moment.x);
    h = (pow(_e42, 1.6f) * f_2.params.y);
    let near = (length((centre - f_2.moment.yz)) / 150f);
    let _e55 = h;
    h = (_e55 + ((f_2.moment.w * exp(((-(near) * near) * 2.2f))) * 0.9f));
    let _e67 = h;
    let r = (step_ * (0.055f + (0.29f * saturate(_e67))));
    let _e79 = h;
    let lift = (vec2<f32>(0f, (-(step_) * 0.14f)) * saturate(_e79));
    let away = length(((f_2.at - centre) - lift));
    let dot_ = saturate((((r - away) * f_2.box.w) + 0.5f));
    let from_centre = (f_2.at - centre);
    let wide = (((r * r) * 5f) + 1f);
    let end = exp((((-0.25f * step_) * step_) / wide));
    let _e112 = h;
    let glow = ((max((exp((-(dot(from_centre, from_centre)) / wide)) - end), 0f) * saturate(_e112)) * 0.42f);
    let _e119 = h;
    let _e124 = blend(f_2.color1_, f_2.color2_, ((_e119 * 1.7f) - 0.2f));
    let _e126 = h;
    let _e131 = blend(_e124, f_2.color3_, ((_e126 * 1.7f) - 0.85f));
    let _e132 = h;
    let shade = (0.3f + (0.7f * saturate((_e132 * 1.4f))));
    let ground = (f_2.color0_.xyz * (1f + (0.25f * (0.5f - (f_2.at.y / f_2.box.y)))));
    let _e156 = lit(ground, (_e131.xyz * glow));
    let color = mix(_e156, mix(ground, _e131.xyz, shade), (dot_ * _e131.w));
    return vec4<f32>(color, max(f_2.color0_.w, (dot_ * _e131.w)));
}

@fragment 
fn fill(f: Fill) -> @location(0) vec4<f32> {
    let _e1 = coverage(f);
    let covered = (_e1 * f.opacity);
    let _e4 = paint(f);
    let _e8 = chances(floor(f.pos.xy));
    let bright = dot(_e4.xyz, vec3<f32>(0.3f, 0.59f, 0.11f));
    let grain = ((((_e8.x + _e8.y) - 1f) * f.params.z) * (0.12f + (bright * (1f - bright))));
    let rgb = saturate(((_e4.xyz + vec3(grain)) + vec3(((_e8.x - 0.5f) / 255f))));
    let alpha = (saturate(_e4.w) * covered);
    return vec4<f32>((rgb * alpha), alpha);
}
