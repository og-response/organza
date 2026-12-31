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

fn chances(cell_1: vec2<f32>) -> vec2<f32> {
    let _e1 = stirred(cell_1);
    return (vec2<f32>(f32((_e1 & 65535u)), f32((_e1 >> 16u))) / vec2(65536f));
}

fn blend(a: vec4<f32>, b: vec4<f32>, t: f32) -> vec4<f32> {
    let w = saturate(t);
    return vec4<f32>(sqrt(mix((a.xyz * a.xyz), (b.xyz * b.xyz), w)), mix(a.w, b.w, w));
}

fn palette(f_3: Fill, t_1: f32) -> vec4<f32> {
    let at_1 = (saturate(t_1) * 3f);
    let _e10 = blend(f_3.color0_, f_3.color1_, smoothstep(0f, 1f, at_1));
    let _e15 = blend(_e10, f_3.color2_, smoothstep(1f, 2f, at_1));
    let _e20 = blend(_e15, f_3.color3_, smoothstep(2f, 3f, at_1));
    return _e20;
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

fn cloth(p_1: vec2<f32>, t_2: f32) -> f32 {
    var q: vec2<f32>;

    q = p_1;
    let _e4 = q.x;
    let _e6 = q.y;
    let _e16 = q.y;
    q.x = (_e4 + ((0.42f * sin(((_e6 * 1.5f) + (t_2 * 0.7f)))) + (0.16f * sin((((_e16 * 3.7f) - (t_2 * 0.9f)) + 1.7f)))));
    let _e30 = q.y;
    let _e32 = q.x;
    let _e42 = q.x;
    q.y = (_e30 + ((0.3f * sin(((_e32 * 1.9f) - (t_2 * 0.5f)))) + (0.1f * sin(((_e42 * 4.3f) + (t_2 * 0.8f))))));
    let _e54 = q.x;
    let _e58 = q.y;
    let long = sin(((_e54 * 4.2f) + (0.9f * sin(((_e58 * 1.3f) + (t_2 * 0.4f))))));
    let _e70 = q.x;
    let _e74 = q.y;
    let _e82 = q.y;
    let short = sin(((((_e70 * 9.7f) + (_e74 * 1.9f)) - (t_2 * 0.6f)) + (1.6f * sin((_e82 * 2.1f)))));
    return ((0.5f * long) + ((0.2f * short) * (0.65f + (0.35f * long))));
}

fn paint(f_5: Fill) -> vec4<f32> {
    var color: vec3<f32>;

    let t_3 = (f_5.moment.x * 0.55f);
    let _e5 = middle(f_5);
    let _e9 = turned((_e5 * 1.5f), -0.6f);
    let _e11 = cloth(_e9, t_3);
    let _e15 = cloth((_e9 + vec2<f32>(0.01f, 0f)), t_3);
    let slope_x = ((_e15 - _e11) / 0.01f);
    let _e21 = cloth((_e9 + vec2<f32>(0f, 0.01f)), t_3);
    let slope_y = ((_e21 - _e11) / 0.01f);
    let n = normalize(vec3<f32>(((vec2<f32>(-(slope_x), -(slope_y)) * 0.42f) * f_5.params.y), 1f));
    let light_1 = vec3<f32>(-0.621119f, -0.42075804f, 0.6611912f);
    let toward = dot(n, light_1);
    let soft = pow((0.5f + (0.5f * toward)), 2.2f);
    let sheen = pow(saturate(dot(n, normalize((light_1 + vec3<f32>(0f, 0f, 1f))))), 38f);
    let edge_1 = (pow((1f - n.z), 1.6f) * saturate((toward + 0.35f)));
    let deep = smoothstep(-0.75f, 0.65f, _e11);
    let _e73 = palette(f_5, (soft * (0.45f + (0.42f * deep))));
    color = _e73.xyz;
    let _e76 = color;
    let _e88 = lit(_e76, ((f_5.color3_.xyz * (0.75f * sheen)) + (f_5.color2_.xyz * (0.4f * edge_1))));
    color = _e88;
    let thread = (sin(((f_5.at.x + (f_5.at.y * 0.35f)) * 2.1f)) * sin(((f_5.at.y - (f_5.at.x * 0.35f)) * 2.1f)));
    let _e110 = color;
    color = (_e110 * (1f + ((thread * 0.03f) * f_5.params.w)));
    let _e119 = color;
    let _e120 = palette(f_5, deep);
    return vec4<f32>(_e119, _e120.w);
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
