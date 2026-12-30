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

fn coverage(f_2: Fill) -> f32 {
    let half = (0.5f * f_2.box.xy);
    let q_1 = ((abs((f_2.at - half)) - half) + vec2(f_2.box.z));
    let edge = ((length(max(q_1, vec2(0f))) + min(max(q_1.x, q_1.y), 0f)) - f_2.box.z);
    let cut = saturate(((min((f_2.at - f_2.cut.xy), (f_2.cut.zw - f_2.at)) * f_2.box.w) + vec2(0.5f)));
    return ((saturate((0.5f - (edge * f_2.box.w))) * cut.x) * cut.y);
}

fn dust(at: vec2<f32>, t_1: f32, cell_size: f32, seed: f32) -> f32 {
    let q_2 = (at + vec2<f32>(((sin(((t_1 * 0.31f) + seed)) * 22f) + (t_1 * 3f)), (t_1 * (5f + seed))));
    let cell_4 = floor((q_2 / vec2(cell_size)));
    let _e25 = chances((cell_4 + vec2((seed * 17f))));
    let apart = (q_2 - (((cell_4 + vec2(0.2f)) + (0.6f * _e25)) * cell_size));
    let life = (0.5f + (0.5f * sin(((t_1 * (0.6f + _e25.x)) + (_e25.y * TAU)))));
    let _e56 = chance((cell_4 + vec2(seed)));
    return ((smoothstep((1.5f + _e25.y), 0f, length(apart)) * life) * step(0.45f, _e56));
}

fn paint(f_3: Fill) -> vec4<f32> {
    var color: vec3<f32>;

    let t_2 = f_3.moment.x;
    let _e3 = unit(f_3);
    let lean = (((f_3.moment.y / f_3.box.x) - 0.5f) * f_3.moment.w);
    let source = vec2<f32>((f_3.box.x * ((0.5f + (0.12f * sin((t_2 * 0.11f)))) + (0.16f * lean))), (-0.42f * f_3.box.y));
    let ray = (f_3.at - source);
    let far = (length(ray) / _e3);
    let angle_1 = (atan2(ray.x, ray.y) - (lean * 0.25f));
    let _e50 = noise(vec2<f32>(((angle_1 * 5f) + (t_2 * 0.05f)), (t_2 * 0.1f)));
    let _e61 = noise(vec2<f32>(((angle_1 * 15f) - (t_2 * 0.09f)), ((t_2 * 0.16f) + 5f)));
    let _e72 = noise(vec2<f32>(((angle_1 * 43f) + (t_2 * 0.12f)), ((t_2 * 0.21f) + 11f)));
    let shaft = saturate((((0.34f + (0.52f * _e50)) + (0.3f * _e61)) + (0.12f * _e72)));
    let cone = exp(((-(angle_1) * angle_1) * 2.6f));
    let fade = (exp((-(far) * 1.05f)) * 2.1f);
    let light_1 = ((((shaft * shaft) * cone) * fade) * f_3.params.y);
    let _e107 = blend(f_3.color3_, f_3.color2_, ((far * 0.9f) - 0.15f));
    let _e117 = blend(_e107, f_3.color1_, (((far * 0.9f) - 0.75f) + (abs(angle_1) * 0.5f)));
    let haze = ((exp((-(far) * 1.9f)) * 0.55f) * f_3.params.y);
    let _e138 = lit(f_3.color0_.xyz, ((_e117.xyz * _e117.xyz) * ((light_1 * 2.1f) + (haze * 0.6f))));
    color = _e138;
    let _e143 = dust(f_3.at, t_2, 46f, 1f);
    let _e149 = dust(f_3.at, (t_2 * 0.7f), 31f, 4f);
    let specks = (_e143 + (0.7f * _e149));
    let _e153 = color;
    let _e165 = lit(_e153, (((f_3.color3_.xyz * specks) * f_3.params.w) * (0.08f + (light_1 * 1.3f))));
    color = _e165;
    let _e166 = color;
    return vec4<f32>(_e166, f_3.color0_.w);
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
