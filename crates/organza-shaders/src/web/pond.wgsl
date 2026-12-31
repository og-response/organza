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

fn blend(a: vec4<f32>, b: vec4<f32>, t: f32) -> vec4<f32> {
    let w_1 = saturate(t);
    return vec4<f32>(sqrt(mix((a.xyz * a.xyz), (b.xyz * b.xyz), w_1)), mix(a.w, b.w, w_1));
}

fn lit(base: vec3<f32>, light: vec3<f32>) -> vec3<f32> {
    return (vec3(1f) - ((vec3(1f) - saturate(base)) * exp(-(light))));
}

fn coverage(f_1: Fill, right: vec2<f32>, down: vec2<f32>) -> f32 {
    var across_edge: f32;
    var on_axis: vec2<f32>;
    var across: vec2<f32>;
    var local: bool;

    let half = (0.5f * f_1.box.xy);
    let q_1 = ((abs((f_1.at - half)) - half) + vec2(f_1.box.z));
    let edge = ((length(max(q_1, vec2(0f))) + min(max(q_1.x, q_1.y), 0f)) - f_1.box.z);
    across_edge = f_1.box.w;
    on_axis = f_1.box.ww;
    if (f_1.box.w <= 0f) {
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
        across = (_e60 * select(vec2(-1f), vec2(1f), (f_1.at >= half)));
        let _e69 = across;
        let _e71 = across;
        across_edge = (1f / max(length(vec2<f32>(dot(_e69, right), dot(_e71, down))), 0.000001f));
        on_axis = (vec2(1f) / max(vec2<f32>(length(vec2<f32>(right.x, down.x)), length(vec2<f32>(right.y, down.y))), vec2(0.000001f)));
    }
    let _e103 = on_axis;
    let cut = saturate(((min((f_1.at - f_1.cut.xy), (f_1.cut.zw - f_1.at)) * _e103) + vec2(0.5f)));
    let _e109 = across_edge;
    return ((saturate((0.5f - (edge * _e109))) * cut.x) * cut.y);
}

fn swell(p_1: vec2<f32>, t_1: f32) -> f32 {
    let _e15 = noise(((p_1 * 1.4f) + vec2((t_1 * 0.12f))));
    let one = sin(((dot(p_1, vec2<f32>(4.1f, 2.3f)) - (t_1 * 1.3f)) + (1.6f * _e15)));
    let _e36 = noise((((p_1 * 1.1f) - vec2((t_1 * 0.1f))) + vec2(5f)));
    let two = sin(((dot(p_1, vec2<f32>(-2.7f, 4.9f)) - (t_1 * 0.9f)) + (1.2f * _e36)));
    let ring = sin(((length((p_1 - vec2<f32>(0.35f, -0.25f))) * 9f) - (t_1 * 1.7f)));
    return (((((one * 0.45f) + (two * 0.35f)) + (ring * 0.2f)) * 0.5f) + 0.5f);
}

fn paint(f_2: Fill) -> vec4<f32> {
    var h: f32;

    let step_ = ((22f * max(f_2.params.w, 0.2f)) * max(f_2.params.x, 0.05f));
    let start = ((0.5f * f_2.box.xy) - vec2((0.5f * step_)));
    let cell_5 = round(((f_2.at - start) / vec2(step_)));
    let centre = (start + (cell_5 * step_));
    let size = sqrt((f_2.box.x * f_2.box.y));
    let p_2 = ((centre - (0.5f * f_2.box.xy)) / vec2(size));
    let _e42 = swell(p_2, f_2.moment.x);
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
