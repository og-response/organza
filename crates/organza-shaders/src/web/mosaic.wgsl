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

fn cloud(p_2: vec2<f32>) -> f32 {
    let _e2 = turned(p_2, 0.6f);
    let q_1 = ((_e2 * 2.03f) + vec2(17.1f));
    let _e9 = turned(q_1, 0.6f);
    let r = ((_e9 * 2.01f) + vec2(9.7f));
    let _e15 = noise(p_2);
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

fn coverage(f_1: Fill, right: vec2<f32>, down: vec2<f32>) -> f32 {
    var across_edge: f32;
    var on_axis: vec2<f32>;
    var across: vec2<f32>;
    var local: bool;

    let half = (0.5f * f_1.box.xy);
    let q_2 = ((abs((f_1.at - half)) - half) + vec2(f_1.box.z));
    let edge = ((length(max(q_2, vec2(0f))) + min(max(q_2.x, q_2.y), 0f)) - f_1.box.z);
    across_edge = f_1.box.w;
    on_axis = f_1.box.ww;
    if (f_1.box.w <= 0f) {
        across = select(vec2<f32>(0f, 1f), vec2<f32>(1f, 0f), (q_2.x > q_2.y));
        if (q_2.x > 0f) {
            local = (q_2.y > 0f);
        } else {
            local = false;
        }
        let _e58 = local;
        if _e58 {
            across = normalize(q_2);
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

fn paint(f_2: Fill) -> vec4<f32> {
    var h: f32;
    var color: vec3<f32>;

    let t_1 = f_2.moment.x;
    let side = ((26f * max(f_2.params.w, 0.2f)) * max(f_2.params.x, 0.05f));
    let start = (0.5f * f_2.box.xy);
    let cell_5 = floor(((f_2.at - start) / vec2(side)));
    let centre = (start + ((cell_5 + vec2(0.5f)) * side));
    let p_3 = ((centre - start) / vec2(sqrt((f_2.box.x * f_2.box.y))));
    let _e37 = chances(cell_5);
    let _e47 = cloud(((p_3 * 2.2f) + vec2<f32>((t_1 * 0.055f), (-(t_1) * 0.035f))));
    let _e54 = noise(((p_3 * 4.5f) - vec2((t_1 * 0.09f))));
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
