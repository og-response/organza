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

fn coverage(f_4: Fill) -> f32 {
    let half = (0.5f * f_4.box.xy);
    let q_2 = ((abs((f_4.at - half)) - half) + vec2(f_4.box.z));
    let edge = ((length(max(q_2, vec2(0f))) + min(max(q_2.x, q_2.y), 0f)) - f_4.box.z);
    let cut = saturate(((min((f_4.at - f_4.cut.xy), (f_4.cut.zw - f_4.at)) * f_4.box.w) + vec2(0.5f)));
    return ((saturate((0.5f - (edge * f_4.box.w))) * cut.x) * cut.y);
}

fn layer(p_5: vec2<f32>, t_1: f32, share: f32, px: f32) -> vec2<f32> {
    var light_1: vec2<f32> = vec2(0f);
    var k: i32 = 0i;

    let cell_4 = floor(p_5);
    loop {
        let _e10 = k;
        if (_e10 < 4i) {
        } else {
            break;
        }
        {
            let _e17 = k;
            let _e22 = k;
            let at = ((cell_4 + select(vec2(0f), vec2(1f), vec2<bool>(((_e17 & 1i) == 1i), ((_e22 & 2i) == 2i)))) - step(fract(p_5), vec2(0.5f)));
            let _e35 = chances(at);
            let apart = (((p_5 - at) - vec2(0.5f)) - ((_e35 - vec2(0.5f)) * 0.8f));
            let _e49 = chance((at + vec2(47f)));
            let _e57 = chance((at + vec2(13f)));
            let shines = step((1f - (0.62f * share)), _e57);
            let bright = (shines * (0.18f + ((((0.82f * _e49) * _e49) * _e49) * _e49)));
            let away = length(apart);
            let twinkle = (0.8f + (0.2f * sin(((t_1 * (0.7f + (_e35.x * 2f))) + (_e35.y * TAU)))));
            let core = smoothstep((px * (1.3f + _e49)), (px * 0.2f), away);
            let halo = (((((0.001f / ((away * away) + 0.001f)) * smoothstep(0.5f, 0f, away)) * _e49) * _e49) * _e49);
            let _e101 = light_1;
            light_1 = (_e101 + vec2<f32>((((core + (halo * 0.55f)) * bright) * twinkle), (halo * bright)));
        }
        continuing {
            let _e110 = k;
            k = (_e110 + 1i);
        }
    }
    let _e113 = light_1;
    return _e113;
}

fn paint(f_5: Fill) -> vec4<f32> {
    var color: vec3<f32>;
    var cells: f32 = 6f;
    var speed: f32 = 1f;
    var k_1: i32 = 0i;

    let t_2 = f_5.moment.x;
    let _e3 = middle(f_5);
    let _e4 = pointer(f_5);
    let lean = ((_e4 * f_5.moment.w) * 0.06f);
    let way = vec2<f32>((t_2 * 0.01f), (t_2 * 0.004f));
    let q_3 = (((_e3 * 1.3f) + (way * 1.5f)) + (lean * 0.3f));
    let _e26 = cloud((q_3 + vec2(4f)));
    let _e32 = cloud(((q_3 * 1.1f) - vec2(8f)));
    let warp = vec2<f32>(_e26, _e32);
    let _e43 = cloud((((q_3 * 1.2f) + (warp * 1.1f)) + vec2((t_2 * 0.012f))));
    let thick = smoothstep(-0.38f, 0.62f, (_e43 + 0.06f));
    let other = smoothstep(-0.05f, 0.6f, warp.x);
    let lanes = smoothstep(0.02f, 0.3f, abs((warp.y + 0.05f)));
    let _e62 = blend(f_5.color1_, f_5.color2_, other);
    let hue = _e62.xyz;
    color = f_5.color0_.xyz;
    let _e67 = color;
    let _e80 = lit(_e67, (((((hue * hue) * thick) * (0.45f + (0.55f * lanes))) * 1.9f) * f_5.params.y));
    color = _e80;
    loop {
        let _e87 = k_1;
        if (_e87 < 3i) {
        } else {
            break;
        }
        {
            let _e90 = cells;
            let _e91 = unit(f_5);
            let fit = min(_e90, (_e91 / 30f));
            let _e95 = speed;
            let _e100 = speed;
            let _e104 = k_1;
            let _e112 = unit(f_5);
            let _e114 = layer(((((_e3 + ((way * _e95) * 2f)) + (lean * _e100)) * fit) + vec2((f32(_e104) * 31.7f))), t_2, f_5.params.w, (fit / _e112));
            let _e115 = color;
            let _e120 = speed;
            let _e131 = lit(_e115, (((f_5.color3_.xyz * _e114.x) * ((1.4f / _e120) + 0.5f)) + ((hue * _e114.y) * 0.8f)));
            color = _e131;
            let _e132 = cells;
            cells = (_e132 * 1.75f);
            let _e135 = speed;
            speed = (_e135 * 0.6f);
        }
        continuing {
            let _e138 = k_1;
            k_1 = (_e138 + 1i);
        }
    }
    let _e141 = color;
    return vec4<f32>(_e141, f_5.color0_.w);
}

@fragment 
fn fill(f: Fill) -> @location(0) vec4<f32> {
    let _e1 = coverage(f);
    let covered = (_e1 * f.opacity);
    let _e4 = paint(f);
    let _e8 = chances(floor(f.pos.xy));
    let bright_1 = dot(_e4.xyz, vec3<f32>(0.3f, 0.59f, 0.11f));
    let grain = ((((_e8.x + _e8.y) - 1f) * f.params.z) * (0.12f + (bright_1 * (1f - bright_1))));
    let rgb = saturate(((_e4.xyz + vec3(grain)) + vec3(((_e8.x - 0.5f) / 255f))));
    let alpha = (saturate(_e4.w) * covered);
    return vec4<f32>((rgb * alpha), alpha);
}
