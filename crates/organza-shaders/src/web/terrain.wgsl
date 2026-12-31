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

fn turned(p: vec2<f32>, angle: f32) -> vec2<f32> {
    let s = sin(angle);
    let c = cos(angle);
    return vec2<f32>(((p.x * c) - (p.y * s)), ((p.x * s) + (p.y * c)));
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
    let angle_1 = (_e2 * TAU);
    return dot(vec2<f32>(cos(angle_1), sin(angle_1)), from_corner);
}

fn noise(p_1: vec2<f32>) -> f32 {
    let cell_4 = floor(p_1);
    let q = (p_1 - cell_4);
    let w = (((q * q) * q) * ((q * ((q * 6f) - vec2(15f))) + vec2(10f)));
    let _e15 = slope(cell_4, q);
    let _e24 = slope((cell_4 + vec2<f32>(1f, 0f)), (q - vec2<f32>(1f, 0f)));
    let top = mix(_e15, _e24, w.x);
    let _e35 = slope((cell_4 + vec2<f32>(0f, 1f)), (q - vec2<f32>(0f, 1f)));
    let _e42 = slope((cell_4 + vec2(1f)), (q - vec2(1f)));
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
    var h: f32;

    let t_1 = (f_5.moment.x * 0.045f);
    let _e5 = middle(f_5);
    let _e6 = pointer(f_5);
    let apart = (_e5 - _e6);
    let q_2 = ((_e5 * 1.35f) + vec2<f32>((t_1 * 0.6f), (-(t_1) * 0.4f)));
    let _e20 = noise((q_2 + vec2<f32>(0f, t_1)));
    let _e24 = turned(q_2, 0.7f);
    let _e34 = noise((((_e24 * 2.1f) + vec2(9f)) - vec2((t_1 * 0.8f))));
    let _e39 = turned(q_2, 1.9f);
    let _e45 = noise(((_e39 * 4.3f) + vec2(31f)));
    h = (((_e20 * 0.62f) + (_e34 * 0.26f)) + (_e45 * 0.06f));
    let _e50 = h;
    h = ((_e50 * f_5.params.y) + ((0.42f * f_5.moment.w) * exp((-(dot(apart, apart)) * 11f))));
    let _e65 = h;
    let level = ((_e65 * 11f) * max(f_5.params.w, 0.1f));
    let _e73 = fwidth(level);
    let steep = max(_e73, 0.0001f);
    let nearest = round(level);
    let away = ((abs((level - nearest)) / steep) / f_5.box.w);
    let main = (1f - step(0.5f, abs((nearest - (5f * round((nearest / 5f)))))));
    let line = saturate((((mix(0.5f, 0.95f, main) - away) * f_5.box.w) + 0.5f));
    let room = smoothstep(0.75f, 0.25f, steep);
    let _e107 = h;
    let height = saturate(((_e107 * 0.75f) + 0.5f));
    let _e119 = blend(f_5.color1_, f_5.color2_, ((height * 2f) - 0.35f));
    let _e125 = blend(_e119, f_5.color3_, ((height * 2f) - 1.05f));
    let _e138 = lit(f_5.color0_.xyz, ((_e125.xyz * _e125.xyz) * (0.03f + (((0.16f * height) * height) * height))));
    let ink = ((((line * room) * mix(0.42f, 0.95f, main)) * (0.35f + (0.65f * height))) * _e125.w);
    let glow = ((((exp((-(away) * 0.55f)) * main) * room) * 0.16f) * height);
    let _e162 = lit(_e138, (_e125.xyz * glow));
    return vec4<f32>(mix(_e162, _e125.xyz, ink), max(f_5.color0_.w, ink));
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
    let rgb = saturate(((_e29.xyz + vec3(grain)) + vec3(((_e34.x - 0.5f) / 255f))));
    let alpha = (saturate(_e29.w) * covered);
    return vec4<f32>((rgb * alpha), alpha);
}
