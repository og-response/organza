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

fn blend(a: vec4<f32>, b: vec4<f32>, t: f32) -> vec4<f32> {
    let w_1 = saturate(t);
    return vec4<f32>(sqrt(mix((a.xyz * a.xyz), (b.xyz * b.xyz), w_1)), mix(a.w, b.w, w_1));
}

fn palette(f_1: Fill, t_1: f32) -> vec4<f32> {
    let at_1 = (saturate(t_1) * 3f);
    let _e10 = blend(f_1.color0_, f_1.color1_, smoothstep(0f, 1f, at_1));
    let _e15 = blend(_e10, f_1.color2_, smoothstep(1f, 2f, at_1));
    let _e20 = blend(_e15, f_1.color3_, smoothstep(2f, 3f, at_1));
    return _e20;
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

fn paint(f_3: Fill) -> vec4<f32> {
    var ink: vec3<f32>;

    let t_2 = f_3.moment.x;
    let loud = clamp(f_3.params.y, 0f, 1.5f);
    let half_1 = ((0.5f * min(f_3.box.x, f_3.box.y)) * max(f_3.params.x, 0.01f));
    let p_2 = ((f_3.at - (0.5f * f_3.box.xy)) / vec2(half_1));
    let far = length(p_2);
    let way = (p_2 / vec2(max(far, 0.0001f)));
    let _e40 = noise(((way * 0.75f) + vec2<f32>((t_2 * 0.5f), 3.1f)));
    let _e49 = noise(((way * 1.5f) + vec2<f32>(7.7f, (-(t_2) * 0.8f))));
    let wave = (_e40 + (0.35f * _e49));
    let edge_1 = (0.6f * ((1f + (0.11f * loud)) + ((0.05f + (0.16f * loud)) * wave)));
    let inside = (far / edge_1);
    let lens = ((p_2 / vec2(edge_1)) * (1f - (0.38f * sqrt(max((1f - (inside * inside)), 0f)))));
    let _e86 = turned(lens, ((f_3.params.w * (1f - inside)) * 2.6f));
    let q_2 = ((_e86 * 0.62f) + vec2<f32>(0f, (t_2 * 0.13f)));
    let _e99 = noise((q_2 + vec2<f32>((t_2 * 0.23f), 1.7f)));
    let _e106 = noise((q_2 + vec2<f32>(5.2f, (-(t_2) * 0.2f))));
    let fold = vec2<f32>(_e99, _e106);
    let _e119 = noise((((q_2 * 0.8f) + (fold * 0.9f)) + vec2<f32>((-(t_2) * 0.14f), 9.4f)));
    let _e130 = noise((((q_2 * 1.1f) - (fold * 1.1f)) + vec2<f32>(3.3f, (t_2 * 0.17f))));
    let _e138 = palette(f_3, ((0.42f + (0.8f * _e119)) + (0.3f * _e130)));
    ink = _e138.xyz;
    let _e141 = ink;
    let _e157 = lit(_e141, (((mix(f_3.color2_.xyz, f_3.color3_.xyz, 0.5f) * loud) * 0.55f) * exp(((-(inside) * inside) * 3f))));
    ink = _e157;
    let n = vec3<f32>((p_2 / vec2(edge_1)), sqrt(max((1f - (inside * inside)), 0f)));
    let light_1 = vec3<f32>(-0.4478998f, -0.64696634f, 0.6171064f);
    let facing = dot(n, light_1);
    let _e172 = ink;
    ink = (_e172 * (0.62f + (0.45f * smoothstep(-0.6f, 0.9f, facing))));
    let rim = pow((1f - n.z), 3f);
    let _e186 = ink;
    let _e202 = lit(_e186, ((mix(f_3.color2_.xyz, f_3.color3_.xyz, 0.5f) * rim) * (0.35f + (0.9f * smoothstep(0.2f, -0.9f, facing)))));
    ink = _e202;
    let shine = ((pow(max(facing, 0f), 26f) * 0.55f) + (pow(max(facing, 0f), 160f) * 0.7f));
    let _e216 = ink;
    let _e218 = lit(_e216, vec3(shine));
    ink = _e218;
    let soft = (1f / max((half_1 * f_3.box.w), 1f));
    let body = saturate((0.5f + ((edge_1 - far) / soft)));
    let out = max((far - edge_1), 0f);
    let glow = ((exp((-(out) * (9f - (3.5f * min(loud, 1f))))) * (0.16f + (0.42f * min(loud, 1f)))) * smoothstep(1f, 0.72f, far));
    let _e262 = noise(((way * 0.9f) + vec2((t_2 * 0.3f))));
    let _e267 = blend(f_3.color1_, f_3.color2_, (0.5f + (0.5f * _e262)));
    let halo = _e267.xyz;
    let alpha = (body + (glow * (1f - body)));
    let _e273 = ink;
    return vec4<f32>((((_e273 * body) + ((halo * glow) * (1f - body))) / vec3(max(alpha, 0.0001f))), alpha);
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
    let alpha_1 = (saturate(_e29.w) * covered);
    return vec4<f32>((rgb * alpha_1), alpha_1);
}
