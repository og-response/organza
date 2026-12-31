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

fn coverage(f_3: Fill) -> f32 {
    let half = (0.5f * f_3.box.xy);
    let q = ((abs((f_3.at - half)) - half) + vec2(f_3.box.z));
    let edge = ((length(max(q, vec2(0f))) + min(max(q.x, q.y), 0f)) - f_3.box.z);
    let cut = saturate(((min((f_3.at - f_3.cut.xy), (f_3.cut.zw - f_3.at)) * f_3.box.w) + vec2(0.5f)));
    return ((saturate((0.5f - (edge * f_3.box.w))) * cut.x) * cut.y);
}

fn paint(f_4: Fill) -> vec4<f32> {
    var color: vec3<f32>;
    var k: i32 = 0i;

    let t_1 = (f_4.moment.x * 0.2f);
    let _e5 = middle(f_4);
    let down = (f_4.at.y / f_4.box.y);
    let sun = length((_e5 - vec2<f32>(0.32f, -0.34f)));
    let _e22 = blend(f_4.color0_, f_4.color1_, ((down * 0.9f) + 0.1f));
    color = _e22.xyz;
    let _e25 = color;
    let _e36 = lit(_e25, ((f_4.color3_.xyz * exp(((-(sun) * sun) * 9f))) * 0.55f));
    color = _e36;
    loop {
        let _e39 = k;
        if (_e39 < 5i) {
        } else {
            break;
        }
        {
            let _e42 = k;
            let s = (f32(_e42) / 4f);
            let x = ((_e5.x * (1.5f - (0.5f * s))) + (s * 5.3f));
            let ridge = ((sin((((x * 1.9f) + (t_1 * (0.5f + s))) + (s * 4f))) * 0.105f) + (sin((((x * 3.3f) - (t_1 * (0.4f + (0.5f * s)))) + (s * 9f))) * 0.04f));
            let top = ((-0.17f + (s * 0.44f)) - (ridge * f_4.params.y));
            let inside = (_e5.y - top);
            let _e92 = unit(f_4);
            let edge_1 = saturate(((((inside * _e92) * f_4.box.w) * 0.5f) + 0.5f));
            let falls = exp(((-(max(inside, 0f)) * (7.5f - (3f * s))) / max(f_4.params.w, 0.05f)));
            let soft = (0.5f + (0.5f * sin((((x * 5.1f) + (inside * 13f)) - (t_1 * 1.1f)))));
            let _e135 = blend(f_4.color1_, f_4.color2_, (0.25f + (0.75f * s)));
            let hill = _e135.xyz;
            let shade = (hill * (0.42f + ((0.26f * soft) * falls)));
            let _e149 = blend(f_4.color2_, f_4.color3_, (0.55f - (0.35f * s)));
            let _e157 = lit(shade, ((_e149.xyz * falls) * (1f - (0.3f * s))));
            let _e158 = color;
            color = mix(_e158, _e157, edge_1);
        }
        continuing {
            let _e160 = k;
            k = (_e160 + 1i);
        }
    }
    let _e163 = color;
    return vec4<f32>(_e163, f_4.color0_.w);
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
