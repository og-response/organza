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

fn coverage(f_3: Fill, right: vec2<f32>, down: vec2<f32>) -> f32 {
    var across_edge: f32;
    var on_axis: vec2<f32>;
    var across: vec2<f32>;
    var local: bool;

    let half = (0.5f * f_3.box.xy);
    let q_1 = ((abs((f_3.at - half)) - half) + vec2(f_3.box.z));
    let edge = ((length(max(q_1, vec2(0f))) + min(max(q_1.x, q_1.y), 0f)) - f_3.box.z);
    across_edge = f_3.box.w;
    on_axis = f_3.box.ww;
    if (f_3.box.w <= 0f) {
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
        across = (_e60 * select(vec2(-1f), vec2(1f), (f_3.at >= half)));
        let _e69 = across;
        let _e71 = across;
        across_edge = (1f / max(length(vec2<f32>(dot(_e69, right), dot(_e71, down))), 0.000001f));
        on_axis = (vec2(1f) / max(vec2<f32>(length(vec2<f32>(right.x, down.x)), length(vec2<f32>(right.y, down.y))), vec2(0.000001f)));
    }
    let _e103 = on_axis;
    let cut = saturate(((min((f_3.at - f_3.cut.xy), (f_3.cut.zw - f_3.at)) * _e103) + vec2(0.5f)));
    let _e109 = across_edge;
    return ((saturate((0.5f - (edge * _e109))) * cut.x) * cut.y);
}

fn stars(at: vec2<f32>, t_1: f32, share: f32) -> f32 {
    let cell_5 = floor((at / vec2(26f)));
    let _e10 = chances((cell_5 + vec2(3f)));
    let apart = (at - (((cell_5 + vec2(0.15f)) + (0.7f * _e10)) * 26f));
    let _e23 = chance((cell_5 + vec2(91f)));
    let shines = step((1f - (0.34f * share)), _e23);
    let twinkle = (0.65f + (0.35f * sin(((t_1 * (1f + (2f * _e10.x))) + (_e10.y * TAU)))));
    return (((shines * twinkle) * smoothstep(1.25f, 0.1f, length(apart))) * (0.25f + ((0.75f * _e10.x) * _e10.x)));
}

fn curtain(p_1: vec2<f32>, t_2: f32, depth: f32) -> vec2<f32> {
    let _e13 = noise(vec2<f32>(((p_1.x * 0.85f) + (depth * 7.3f)), ((t_2 * 0.16f) + depth)));
    let _e28 = noise(vec2<f32>(((p_1.x * 2.3f) - (t_2 * 0.1f)), ((depth * 3.1f) + (t_2 * 0.11f))));
    let bend = ((_e13 * 0.42f) + (_e28 * 0.13f));
    let foot = ((0.24f - (depth * 0.2f)) + bend);
    let up = (foot - p_1.y);
    let _e54 = noise(vec2<f32>((((p_1.x * 11f) + (bend * 9f)) + (t_2 * 0.35f)), ((t_2 * 0.22f) + (depth * 5f))));
    let _e74 = noise(vec2<f32>((((p_1.x * 29f) - (bend * 14f)) - (t_2 * 0.5f)), ((depth * 11f) + (t_2 * 0.3f))));
    let rays = ((0.62f + (0.38f * _e54)) + (0.22f * _e74));
    let _e90 = noise(vec2<f32>(((p_1.x * 0.9f) - (t_2 * 0.13f)), ((depth * 9f) + (t_2 * 0.07f))));
    let patch_ = smoothstep(-0.55f, 0.65f, (_e90 + 0.12f));
    let below = smoothstep(-0.07f, 0.035f, up);
    let light_1 = (((below * (exp((-(max(up, 0f)) * (2.9f - depth))) + (0.55f * exp((-(max(up, 0f)) * 13f))))) * rays) * patch_);
    return vec2<f32>(max(light_1, 0f), saturate((up * 1.7f)));
}

fn paint(f_4: Fill) -> vec4<f32> {
    var color: vec3<f32>;
    var k: i32 = 0i;

    let t_3 = (f_4.moment.x * 0.9f);
    let _e5 = middle(f_4);
    let down_1 = (f_4.at.y / f_4.box.y);
    color = (f_4.color0_.xyz * (0.55f + (0.75f * down_1)));
    let _e19 = color;
    color = (_e19 + ((f_4.color1_.xyz * 0.1f) * smoothstep(0.45f, 1.05f, down_1)));
    let _e29 = color;
    let _e37 = stars(f_4.at, t_3, f_4.params.w);
    color = (_e29 + ((vec3<f32>(0.85f, 0.92f, 1f) * _e37) * (1f - (0.6f * down_1))));
    loop {
        let _e47 = k;
        if (_e47 < 3i) {
        } else {
            break;
        }
        {
            let _e50 = k;
            let depth_1 = (f32(_e50) * 0.5f);
            let _e54 = curtain(_e5, t_3, depth_1);
            let _e60 = blend(f_4.color1_, f_4.color2_, (_e54.y * 1.9f));
            let _e67 = blend(_e60, f_4.color3_, ((_e54.y * 1.9f) - 0.75f));
            let hue = _e67.xyz;
            let _e69 = color;
            let _e82 = lit(_e69, ((((hue * sqrt(hue)) * _e54.x) * (2.1f - (depth_1 * 0.8f))) * f_4.params.y));
            color = _e82;
        }
        continuing {
            let _e83 = k;
            k = (_e83 + 1i);
        }
    }
    let _e86 = color;
    return vec4<f32>(_e86, f_4.color0_.w);
}

@fragment 
fn fill(told: Fill) -> @location(0) vec4<f32> {
    var f: Fill;

    let right_1 = dpdx(told.at);
    let down_2 = dpdy(told.at);
    let _e5 = coverage(told, right_1, down_2);
    let covered = (_e5 * told.opacity);
    f = told;
    if (told.box.w <= 0f) {
        f.box.w = (1f / sqrt(max(abs(((right_1.x * down_2.y) - (right_1.y * down_2.x))), 0.000000001f)));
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
