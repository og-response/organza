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

fn stirred(cell: vec2<f32>) -> u32 {
    var bits: u32;

    let at_1 = vec2<u32>(vec2<i32>(cell));
    bits = (((at_1.x * 2748931179u) + (at_1.y * 1603150295u)) + 745650255u);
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

fn blend(a: vec4<f32>, b: vec4<f32>, t: f32) -> vec4<f32> {
    let w_1 = saturate(t);
    return vec4<f32>(sqrt(mix((a.xyz * a.xyz), (b.xyz * b.xyz), w_1)), mix(a.w, b.w, w_1));
}

fn lit(base: vec3<f32>, light: vec3<f32>) -> vec3<f32> {
    return (vec3(1f) - ((vec3(1f) - saturate(base)) * exp(-(light))));
}

fn coverage(f_2: Fill, right: vec2<f32>, down: vec2<f32>) -> f32 {
    var across_edge: f32;
    var on_axis: vec2<f32>;
    var across: vec2<f32>;
    var local: bool;

    let half = (0.5f * f_2.box.xy);
    let q_1 = ((abs((f_2.at - half)) - half) + vec2(f_2.box.z));
    let edge = ((length(max(q_1, vec2(0f))) + min(max(q_1.x, q_1.y), 0f)) - f_2.box.z);
    across_edge = f_2.box.w;
    on_axis = f_2.box.ww;
    if (f_2.box.w <= 0f) {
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
        across = (_e60 * select(vec2(-1f), vec2(1f), (f_2.at >= half)));
        let _e69 = across;
        let _e71 = across;
        across_edge = (1f / max(length(vec2<f32>(dot(_e69, right), dot(_e71, down))), 0.000001f));
        on_axis = (vec2(1f) / max(vec2<f32>(length(vec2<f32>(right.x, down.x)), length(vec2<f32>(right.y, down.y))), vec2(0.000001f)));
    }
    let _e103 = on_axis;
    let cut = saturate(((min((f_2.at - f_2.cut.xy), (f_2.cut.zw - f_2.at)) * _e103) + vec2(0.5f)));
    let _e109 = across_edge;
    return ((saturate((0.5f - (edge * _e109))) * cut.x) * cut.y);
}

fn dust(at: vec2<f32>, t_1: f32, cell_size: f32, seed: f32) -> f32 {
    let q_2 = (at + vec2<f32>(((sin(((t_1 * 0.31f) + seed)) * 22f) + (t_1 * 3f)), (t_1 * (5f + seed))));
    let cell_5 = floor((q_2 / vec2(cell_size)));
    let _e25 = chances((cell_5 + vec2((seed * 17f))));
    let apart = (q_2 - (((cell_5 + vec2(0.2f)) + (0.6f * _e25)) * cell_size));
    let life = (0.5f + (0.5f * sin(((t_1 * (0.6f + _e25.x)) + (_e25.y * TAU)))));
    let _e56 = chance((cell_5 + vec2(seed)));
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
