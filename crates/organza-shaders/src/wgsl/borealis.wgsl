// Curtains of light over a night sky. The first colour is the night, the others go up a curtain. The detail is how many
// stars there are.

fn curtain(p: vec2<f32>, t: f32, depth: f32) -> vec2<f32> {
    let bend = noise(vec2<f32>(p.x * 0.85 + depth * 7.3, t * 0.16 + depth)) * 0.42
        + noise(vec2<f32>(p.x * 2.3 - t * 0.10, depth * 3.1 + t * 0.11)) * 0.13;
    let foot = 0.24 - depth * 0.20 + bend;
    let up = foot - p.y;
    // Rays stand in the curtain, and drift along it.
    let rays = 0.62 + 0.38 * noise(vec2<f32>(p.x * 11.0 + bend * 9.0 + t * 0.35, t * 0.22 + depth * 5.0))
        + 0.22 * noise(vec2<f32>(p.x * 29.0 - bend * 14.0 - t * 0.5, depth * 11.0 + t * 0.3));
    let patch_ = smoothstep(-0.55, 0.65, noise(vec2<f32>(p.x * 0.9 - t * 0.13, depth * 9.0 + t * 0.07)) + 0.12);
    let below = smoothstep(-0.07, 0.035, up);
    // Brightest at the foot, and then up as far as the rays reach.
    let light = below * (exp(-max(up, 0.0) * (2.9 - depth)) + 0.55 * exp(-max(up, 0.0) * 13.0)) * rays * patch_;
    return vec2<f32>(max(light, 0.0), saturate(up * 1.7));
}

fn stars(at: vec2<f32>, t: f32, share: f32) -> f32 {
    let cell = floor(at / 26.0);
    let seed = chances(cell + 3.0);
    let apart = at - (cell + 0.15 + 0.7 * seed) * 26.0;
    let lot = chance(cell + 91.0);
    let shines = step(1.0 - 0.34 * share, lot);
    let twinkle = 0.65 + 0.35 * sin(t * (1.0 + 2.0 * seed.x) + seed.y * TAU);
    return shines * twinkle * smoothstep(1.25, 0.1, length(apart)) * (0.25 + 0.75 * seed.x * seed.x);
}

fn paint(f: Fill) -> vec4<f32> {
    let t = f.moment.x * 0.9;
    let p = middle(f);
    let down = f.at.y / f.box.y;
    var color = f.color0.rgb * (0.55 + 0.75 * down);
    color += f.color1.rgb * 0.10 * smoothstep(0.45, 1.05, down);
    color += vec3<f32>(0.85, 0.92, 1.0) * stars(f.at, t, f.params.w) * (1.0 - 0.6 * down);
    for (var k = 0; k < 3; k += 1) {
        let depth = f32(k) * 0.5;
        let c = curtain(p, t, depth);
        let hue = blend(blend(f.color1, f.color2, c.y * 1.9), f.color3, c.y * 1.9 - 0.75).rgb;
        color = lit(color, hue * sqrt(hue) * c.x * (2.1 - depth * 0.8) * f.params.y);
    }
    return vec4<f32>(color, f.color0.a);
}
