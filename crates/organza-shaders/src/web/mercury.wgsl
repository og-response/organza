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

fn chances(cell_1: vec2<f32>) -> vec2<f32> {
    let _e1 = stirred(cell_1);
    return (vec2<f32>(f32((_e1 & 65535u)), f32((_e1 >> 16u))) / vec2(65536f));
}

fn blend(a: vec4<f32>, b: vec4<f32>, t: f32) -> vec4<f32> {
    let w = saturate(t);
    return vec4<f32>(sqrt(mix((a.xyz * a.xyz), (b.xyz * b.xyz), w)), mix(a.w, b.w, w));
}

fn palette(f_4: Fill, t_1: f32) -> vec4<f32> {
    let at_1 = (saturate(t_1) * 3f);
    let _e10 = blend(f_4.color0_, f_4.color1_, smoothstep(0f, 1f, at_1));
    let _e15 = blend(_e10, f_4.color2_, smoothstep(1f, 2f, at_1));
    let _e20 = blend(_e15, f_4.color3_, smoothstep(2f, 3f, at_1));
    return _e20;
}

fn coverage(f_5: Fill) -> f32 {
    let half = (0.5f * f_5.box.xy);
    let q_1 = ((abs((f_5.at - half)) - half) + vec2(f_5.box.z));
    let edge = ((length(max(q_1, vec2(0f))) + min(max(q_1.x, q_1.y), 0f)) - f_5.box.z);
    let cut = saturate(((min((f_5.at - f_5.cut.xy), (f_5.cut.zw - f_5.at)) * f_5.box.w) + vec2(0.5f)));
    return ((saturate((0.5f - (edge * f_5.box.w))) * cut.x) * cut.y);
}

fn surface(p: vec2<f32>, t_2: f32) -> f32 {
    var q: vec2<f32>;

    q = p;
    let _e3 = q;
    let _e5 = q.y;
    let _e13 = q.x;
    q = (_e3 + (0.3f * vec2<f32>(sin(((_e5 * 2.3f) + (t_2 * 0.8f))), cos(((_e13 * 1.9f) - (t_2 * 0.7f))))));
    let _e24 = q;
    let _e26 = q.y;
    let _e36 = q.x;
    q = (_e24 + (0.17f * vec2<f32>(sin((((_e26 * 4.1f) - (t_2 * 0.9f)) + 1.3f)), cos((((_e36 * 3.7f) + (t_2 * 0.6f)) + 0.7f)))));
    let _e49 = q;
    let _e51 = q.y;
    let _e59 = q.x;
    q = (_e49 + (0.09f * vec2<f32>(sin(((_e51 * 7.7f) + (t_2 * 0.7f))), cos(((_e59 * 8.3f) - (t_2 * 0.5f))))));
    let _e71 = q.x;
    let _e75 = q.y;
    let _e83 = q.y;
    let _e87 = q.x;
    return ((sin(((_e71 * 2.7f) + (_e75 * 1.1f))) * 0.5f) + (cos((((_e83 * 3.1f) - (_e87 * 0.7f)) + (t_2 * 0.3f))) * 0.5f));
}

fn room(n: vec3<f32>) -> f32 {
    let up = ((-(n.y) * 0.8f) - (n.x * 0.35f));
    let window = (smoothstep(0.1f, 0.26f, up) * (1f - smoothstep(0.52f, 0.66f, up)));
    let sky = (smoothstep(0.55f, 1.05f, up) * 0.55f);
    let floor_ = (smoothstep(-0.2f, -0.75f, up) * 0.42f);
    let strip = (smoothstep(0.05f, 0f, abs((up + 0.42f))) * 0.55f);
    return saturate(((((0.1f + (0.8f * window)) + sky) + floor_) + strip));
}

fn paint(f_6: Fill) -> vec4<f32> {
    let t_3 = (f_6.moment.x * 0.55f);
    let _e5 = middle(f_6);
    let p_1 = (_e5 * 1.45f);
    let _e8 = pointer(f_6);
    let apart = (p_1 - (_e8 * 1.45f));
    let dent = (exp((-(dot(apart, apart)) * 7f)) * f_6.moment.w);
    let _e21 = surface(p_1, t_3);
    let _e25 = surface((p_1 + vec2<f32>(0.008f, 0f)), t_3);
    let slope_x = ((_e25 - _e21) / 0.008f);
    let _e31 = surface((p_1 + vec2<f32>(0f, 0.008f)), t_3);
    let slope_y = ((_e31 - _e21) / 0.008f);
    let tilt = (((vec2<f32>(-(slope_x), -(slope_y)) * 0.4f) - ((apart * dent) * 3.5f)) * f_6.params.y);
    let n_1 = normalize(vec3<f32>(tilt, 1f));
    let mirror = vec3<f32>(((2f * n_1.z) * n_1.xy), (((2f * n_1.z) * n_1.z) - 1f));
    let split = (0.016f * f_6.params.w);
    let _e70 = room((mirror + vec3<f32>(0f, split, 0f)));
    let _e71 = room(mirror);
    let _e76 = room((mirror - vec3<f32>(0f, split, 0f)));
    let light = vec3<f32>(_e70, _e71, _e76);
    let rim = (pow((1f - n_1.z), 3f) * 0.5f);
    let _e87 = palette(f_6, (light.x + rim));
    let _e91 = palette(f_6, (light.y + rim));
    let _e95 = palette(f_6, (light.z + rim));
    let base = vec3<f32>(_e87.x, _e91.y, _e95.z);
    let _e99 = palette(f_6, light.y);
    return vec4<f32>(base, _e99.w);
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
