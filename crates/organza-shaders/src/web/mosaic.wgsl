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

fn turned(p: vec2<f32>, angle: f32) -> vec2<f32> {
    let s = sin(angle);
    let c = cos(angle);
    return vec2<f32>(((p.x * c) - (p.y * s)), ((p.x * s) + (p.y * c)));
}

fn chance(cell: vec2<f32>) -> f32 {
    var p_1: vec3<f32>;

    p_1 = fract((cell.xyx * vec3<f32>(0.1031f, 0.103f, 0.0973f)));
    let _e9 = p_1;
    let _e10 = p_1;
    let _e11 = p_1;
    p_1 = (_e9 + vec3(dot(_e10, (_e11.yzx + vec3(33.33f)))));
    let _e20 = p_1.x;
    let _e22 = p_1.y;
    let _e25 = p_1.z;
    return fract(((_e20 + _e22) * _e25));
}

fn chances(cell_1: vec2<f32>) -> vec2<f32> {
    var p_2: vec3<f32>;

    p_2 = fract((cell_1.xyx * vec3<f32>(0.1031f, 0.103f, 0.0973f)));
    let _e9 = p_2;
    let _e10 = p_2;
    let _e11 = p_2;
    p_2 = (_e9 + vec3(dot(_e10, (_e11.yzx + vec3(33.33f)))));
    let _e19 = p_2;
    let _e21 = p_2;
    let _e24 = p_2;
    return fract(((_e19.xx + _e21.yz) * _e24.zy));
}

fn slope(cell_2: vec2<f32>, from_corner: vec2<f32>) -> f32 {
    let _e2 = chance(cell_2);
    let angle_1 = (_e2 * TAU);
    return dot(vec2<f32>(cos(angle_1), sin(angle_1)), from_corner);
}

fn noise(p_3: vec2<f32>) -> f32 {
    let cell_3 = floor(p_3);
    let q = (p_3 - cell_3);
    let w = (((q * q) * q) * ((q * ((q * 6f) - vec2(15f))) + vec2(10f)));
    let _e15 = slope(cell_3, q);
    let _e24 = slope((cell_3 + vec2<f32>(1f, 0f)), (q - vec2<f32>(1f, 0f)));
    let top = mix(_e15, _e24, w.x);
    let _e35 = slope((cell_3 + vec2<f32>(0f, 1f)), (q - vec2<f32>(0f, 1f)));
    let _e42 = slope((cell_3 + vec2(1f)), (q - vec2(1f)));
    let low = mix(_e35, _e42, w.x);
    return (mix(top, low, w.y) * 1.5f);
}

fn cloud(p_4: vec2<f32>) -> f32 {
    let _e2 = turned(p_4, 0.6f);
    let q_1 = ((_e2 * 2.03f) + vec2(17.1f));
    let _e9 = turned(q_1, 0.6f);
    let r = ((_e9 * 2.01f) + vec2(9.7f));
    let _e15 = noise(p_4);
    let _e18 = noise(q_1);
    let _e22 = noise(r);
    return (((_e15 * 0.57f) + (_e18 * 0.285f)) + (_e22 * 0.145f));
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
    let q_2 = ((abs((f_1.at - half)) - half) + vec2(f_1.box.z));
    let edge = ((length(max(q_2, vec2(0f))) + min(max(q_2.x, q_2.y), 0f)) - f_1.box.z);
    let cut = saturate(((min((f_1.at - f_1.cut.xy), (f_1.cut.zw - f_1.at)) * f_1.box.w) + vec2(0.5f)));
    return ((saturate((0.5f - (edge * f_1.box.w))) * cut.x) * cut.y);
}

fn paint(f_2: Fill) -> vec4<f32> {
    var h: f32;
    var color: vec3<f32>;

    let t_1 = f_2.moment.x;
    let side = ((26f * max(f_2.params.w, 0.2f)) * max(f_2.params.x, 0.05f));
    let start = (0.5f * f_2.box.xy);
    let cell_4 = floor(((f_2.at - start) / vec2(side)));
    let centre = (start + ((cell_4 + vec2(0.5f)) * side));
    let p_5 = ((centre - start) / vec2(sqrt((f_2.box.x * f_2.box.y))));
    let _e37 = chances(cell_4);
    let _e47 = cloud(((p_5 * 2.2f) + vec2<f32>((t_1 * 0.055f), (-(t_1) * 0.035f))));
    let _e54 = noise(((p_5 * 4.5f) - vec2((t_1 * 0.09f))));
    let clouds = (_e47 + (0.5f * _e54));
    let own = (0.5f + (0.5f * sin(((t_1 * (0.35f + (0.5f * _e37.x))) + (_e37.y * TAU)))));
    h = (smoothstep(-0.32f, 0.85f, (clouds + ((own - 0.5f) * 0.55f))) * f_2.params.y);
    let near = (length((centre - f_2.moment.yz)) / 130f);
    let _e91 = h;
    h = saturate((_e91 + ((f_2.moment.w * exp(((-(near) * near) * 2f))) * (0.45f + (0.4f * own)))));
    let half_1 = ((0.5f * side) - 1.25f);
    let q_3 = ((abs((f_2.at - centre)) - vec2(half_1)) + vec2((side * 0.14f)));
    let edge_1 = ((length(max(q_3, vec2(0f))) + min(max(q_3.x, q_3.y), 0f)) - (side * 0.14f));
    let tile = saturate((0.5f - (edge_1 * f_2.box.w)));
    let _e141 = h;
    let _e146 = blend(f_2.color1_, f_2.color2_, ((_e141 * 1.8f) - 0.15f));
    let _e148 = h;
    let _e153 = blend(_e146, f_2.color3_, ((_e148 * 1.8f) - 0.85f));
    let inner = ((f_2.at - centre) / vec2(side));
    let glass = ((1f - (0.32f * (inner.y + 0.5f))) - (0.12f * inner.x));
    let rim = ((smoothstep(-1.6f, -0.2f, edge_1) * saturate((0.35f - inner.y))) * 0.55f);
    let _e183 = h;
    color = mix(f_2.color0_.xyz, (_e153.xyz * glass), (0.09f + (0.91f * _e183)));
    let _e190 = color;
    let _e193 = h;
    let _e197 = lit(_e190, ((_e153.xyz * rim) * (0.12f + _e193)));
    color = _e197;
    let _e208 = h;
    let _e210 = h;
    let shine = (((((_e153.xyz * _e153.xyz) * exp((-(max(edge_1, 0f)) * 0.9f))) * _e208) * _e210) * 0.35f);
    let _e216 = lit(f_2.color0_.xyz, shine);
    let _e217 = color;
    return vec4<f32>(mix(_e216, _e217, (tile * _e153.w)), max(f_2.color0_.w, (tile * _e153.w)));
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
