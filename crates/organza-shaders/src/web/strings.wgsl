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

fn lit(base: vec3<f32>, light: vec3<f32>) -> vec3<f32> {
    return (vec3(1f) - ((vec3(1f) - saturate(base)) * exp(-(light))));
}

fn coverage(f_4: Fill, right: vec2<f32>, down: vec2<f32>) -> f32 {
    var across_edge: f32;
    var on_axis: vec2<f32>;
    var across: vec2<f32>;
    var local: bool;

    let half = (0.5f * f_4.box.xy);
    let q = ((abs((f_4.at - half)) - half) + vec2(f_4.box.z));
    let edge = ((length(max(q, vec2(0f))) + min(max(q.x, q.y), 0f)) - f_4.box.z);
    across_edge = f_4.box.w;
    on_axis = f_4.box.ww;
    if (f_4.box.w <= 0f) {
        across = select(vec2<f32>(0f, 1f), vec2<f32>(1f, 0f), (q.x > q.y));
        if (q.x > 0f) {
            local = (q.y > 0f);
        } else {
            local = false;
        }
        let _e58 = local;
        if _e58 {
            across = normalize(q);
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
    var light_1: vec3<f32> = vec3(0f);
    var k: i32 = 0i;
    var y: f32;

    let t_1 = (f_5.moment.x * 0.5f);
    let _e5 = unit(f_5);
    let _e6 = middle(f_5);
    let _e7 = pointer(f_5);
    let pull = (f_5.moment.w * exp(-(pow(((_e6.x - _e7.x) * 3.2f), 2f))));
    let ends = (smoothstep(0f, 0.18f, (f_5.at.x / f_5.box.x)) * smoothstep(1f, 0.82f, (f_5.at.x / f_5.box.x)));
    let thick = max(f_5.params.w, 0.1f);
    loop {
        let _e46 = k;
        if (_e46 < 26i) {
        } else {
            break;
        }
        {
            let _e49 = k;
            let s = (f32(_e49) / 25f);
            let phase = (s * 2.6f);
            let swing = (((sin((((_e6.x * 2.3f) + (t_1 * 0.9f)) + phase)) * 0.17f) + (sin((((_e6.x * 4.1f) - (t_1 * 0.7f)) + (phase * 1.7f))) * 0.075f)) + (sin((((_e6.x * 1.1f) - (t_1 * 0.5f)) + (phase * 0.6f))) * 0.12f));
            let slope = (((cos((((_e6.x * 2.3f) + (t_1 * 0.9f)) + phase)) * 0.391f) + (cos((((_e6.x * 4.1f) - (t_1 * 0.7f)) + (phase * 1.7f))) * 0.3075f)) + (cos((((_e6.x * 1.1f) - (t_1 * 0.5f)) + (phase * 0.6f))) * 0.132f));
            let spread = ((s - 0.5f) * (0.34f + (0.2f * sin(((_e6.x * 1.3f) + (t_1 * 0.4f))))));
            y = ((swing * f_5.params.y) + spread);
            let _e146 = y;
            let _e148 = y;
            let _e152 = y;
            y = (_e146 + ((((_e7.y - _e148) * pull) * exp(-(pow(((_e7.y - _e152) * 3f), 2f)))) * 0.55f));
            let _e165 = y;
            let away = ((abs((_e6.y - _e165)) * _e5) / sqrt((1f + (((slope * slope) * f_5.params.y) * f_5.params.y))));
            let core = saturate(((((0.55f * thick) - away) * f_5.box.w) + 0.5f));
            let glow = ((0.9f * thick) / (((away * away) * 0.22f) + (2.4f * thick)));
            let _e202 = blend(f_5.color1_, f_5.color2_, (s * 2f));
            let _e208 = blend(_e202, f_5.color3_, ((s * 2f) - 1f));
            let hue = _e208.xyz;
            let beat = (0.35f + (0.95f * (0.5f + (0.5f * sin((((_e6.x * 3f) - (t_1 * 1.6f)) + (s * 9f)))))));
            let _e228 = light_1;
            light_1 = (_e228 + (((hue * sqrt(hue)) * ((core * 1.5f) + (glow * 0.3f))) * beat));
        }
        continuing {
            let _e239 = k;
            k = (_e239 + 1i);
        }
    }
    let ground = (f_5.color0_.xyz * (1f + (0.3f * (0.5f - (f_5.at.y / f_5.box.y)))));
    let _e256 = light_1;
    let _e260 = lit(ground, ((_e256 * ends) * 1.15f));
    return vec4<f32>(_e260, f_5.color0_.w);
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
