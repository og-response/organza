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

fn blend(a: vec4<f32>, b: vec4<f32>, t: f32) -> vec4<f32> {
    let w_1 = saturate(t);
    return vec4<f32>(sqrt(mix((a.xyz * a.xyz), (b.xyz * b.xyz), w_1)), mix(a.w, b.w, w_1));
}

fn palette(f_3: Fill, t_1: f32) -> vec4<f32> {
    let at = (saturate(t_1) * 3f);
    let _e10 = blend(f_3.color0_, f_3.color1_, smoothstep(0f, 1f, at));
    let _e15 = blend(_e10, f_3.color2_, smoothstep(1f, 2f, at));
    let _e20 = blend(_e15, f_3.color3_, smoothstep(2f, 3f, at));
    return _e20;
}

fn lit(base: vec3<f32>, light: vec3<f32>) -> vec3<f32> {
    return (vec3(1f) - ((vec3(1f) - saturate(base)) * exp(-(light))));
}

fn coverage(f_4: Fill) -> f32 {
    let half = (0.5f * f_4.box.xy);
    let q_1 = ((abs((f_4.at - half)) - half) + vec2(f_4.box.z));
    let edge = ((length(max(q_1, vec2(0f))) + min(max(q_1.x, q_1.y), 0f)) - f_4.box.z);
    let cut = saturate(((min((f_4.at - f_4.cut.xy), (f_4.cut.zw - f_4.at)) * f_4.box.w) + vec2(0.5f)));
    return ((saturate((0.5f - (edge * f_4.box.w))) * cut.x) * cut.y);
}

fn net(p_4: vec2<f32>, t_2: f32) -> f32 {
    var nearest: f32 = 8f;
    var second: f32 = 8f;
    var k: i32 = 0i;

    let cell_4 = floor(p_4);
    let q_2 = (p_4 - cell_4);
    loop {
        let _e10 = k;
        if (_e10 < 9i) {
        } else {
            break;
        }
        {
            let _e13 = k;
            let _e17 = k;
            let by = (vec2<f32>(f32((_e13 % 3i)), f32((_e17 / 3i))) - vec2(1f));
            let _e26 = chances((cell_4 + by));
            let lot = (_e26 * TAU);
            let apart = (((by + vec2(0.5f)) + (0.38f * sin((lot + (t_2 * vec2<f32>(0.9f, 1.1f)))))) - q_2);
            let away = length(apart);
            let _e43 = second;
            let _e44 = nearest;
            second = min(_e43, max(away, _e44));
            let _e47 = nearest;
            nearest = min(_e47, away);
        }
        continuing {
            let _e49 = k;
            k = (_e49 + 1i);
        }
    }
    let _e52 = second;
    let _e53 = nearest;
    let _e59 = nearest;
    return (exp((-((_e52 - _e53)) * 5.5f)) * (0.45f + (0.75f * _e59)));
}

fn paint(f_5: Fill) -> vec4<f32> {
    var p_5: vec2<f32>;

    let t_3 = (f_5.moment.x * 0.9f);
    let _e5 = middle(f_5);
    p_5 = (_e5 * 4.4f);
    let apart_1 = (f_5.at - f_5.moment.yz);
    let away_1 = length(apart_1);
    let ring = (((sin(((away_1 * 0.085f) - (f_5.moment.x * 5f))) * exp((-(away_1) / 110f))) * smoothstep(0f, 45f, away_1)) * f_5.moment.w);
    let _e34 = p_5;
    p_5 = (_e34 + (((apart_1 / vec2(max(away_1, 1f))) * ring) * 0.16f));
    let _e43 = p_5;
    let _e45 = p_5.y;
    let _e53 = p_5.x;
    let _e63 = p_5;
    let _e70 = noise(((_e63 * 0.9f) + vec2((t_3 * 0.2f))));
    p_5 = (_e43 + ((0.24f * vec2<f32>(sin(((_e45 * 1.9f) + (t_3 * 0.7f))), cos(((_e53 * 1.7f) - (t_3 * 0.6f))))) + vec2((0.2f * _e70))));
    let _e76 = p_5;
    let _e77 = net(_e76, t_3);
    let _e78 = p_5;
    let _e80 = turned(_e78, 0.8f);
    let _e88 = net(((_e80 * 1.45f) + vec2(7f)), (t_3 * 1.15f));
    let light_1 = (((_e77 * 0.8f) + (_e88 * 0.45f)) + ((_e77 * _e88) * 0.5f));
    let sharp = (2f * max(f_5.params.w, 0.1f));
    let net_1 = pow(vec3(saturate((light_1 * 1.02f))), vec3<f32>((sharp * 1.12f), sharp, (sharp * 0.9f)));
    let far = smoothstep(0f, 1f, light_1);
    let _e117 = p_5;
    let _e124 = noise(((_e117 * 0.25f) + vec2((t_3 * 0.03f))));
    let depth = (0.5f + (0.5f * _e124));
    let slant = (1f - (f_5.at.y / f_5.box.y));
    let _e146 = palette(f_5, (((0.06f + (0.3f * depth)) + (0.24f * slant)) + (0.16f * far)));
    let base_1 = _e146.xyz;
    let sun = ((net_1 * f_5.color3_.xyz) * (0.65f + (0.75f * slant)));
    let _e167 = lit(base_1, (((sun * 1.3f) + vec3((max(ring, 0f) * 0.12f))) * f_5.params.y));
    return vec4<f32>(_e167, f_5.color0_.w);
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
