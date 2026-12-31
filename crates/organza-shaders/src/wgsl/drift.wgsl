// A flight among the stars, with a nebula behind them. The first colour is space, the second and third the nebula, the
// fourth the stars. The detail is how many stars there are. What is nearer moves more with the pointer.

fn layer(p: vec2<f32>, t: f32, share: f32, px: f32) -> vec2<f32> {
    let cell = floor(p);
    var light = vec2<f32>(0.0);
    for (var k = 0; k < 4; k += 1) {
        // The star of a cell may shine into the next one.
        let at = cell + select(vec2<f32>(0.0), vec2<f32>(1.0), vec2<bool>((k & 1) == 1, (k & 2) == 2))
            - step(fract(p), vec2<f32>(0.5));
        let lot = chances(at);
        let apart = p - at - 0.5 - (lot - 0.5) * 0.8;
        let size = chance(at + 47.0);
        let shines = step(1.0 - 0.62 * share, chance(at + 13.0));
        let bright = shines * (0.18 + 0.82 * size * size * size * size);
        let away = length(apart);
        let twinkle = 0.8 + 0.2 * sin(t * (0.7 + lot.x * 2.0) + lot.y * TAU);
        let core = smoothstep(px * (1.3 + size), px * 0.2, away);
        let halo = 0.0010 / (away * away + 0.0010) * smoothstep(0.5, 0.0, away) * size * size * size;
        light += vec2<f32>((core + halo * 0.55) * bright * twinkle, halo * bright);
    }
    return light;
}

fn paint(f: Fill) -> vec4<f32> {
    let t = f.moment.x;
    let p = middle(f);
    let lean = pointer(f) * f.moment.w * 0.06;
    let way = vec2<f32>(t * 0.010, t * 0.004);
    let q = p * 1.3 + way * 1.5 + lean * 0.3;
    let warp = vec2<f32>(cloud(q + 4.0), cloud(q * 1.1 - 8.0));
    let gas = cloud(q * 1.2 + warp * 1.1 + t * 0.012);
    let thick = smoothstep(-0.38, 0.62, gas + 0.06);
    let other = smoothstep(-0.05, 0.60, warp.x);
    let lanes = smoothstep(0.02, 0.30, abs(warp.y + 0.05));
    let hue = blend(f.color1, f.color2, other).rgb;
    var color = f.color0.rgb;
    color = lit(color, hue * hue * thick * (0.45 + 0.55 * lanes) * 1.9 * f.params.y);
    var cells = 6.0;
    var speed = 1.0;
    for (var k = 0; k < 3; k += 1) {
        // In a small box too, a star has room around it.
        let fit = min(cells, unit(f) / 30.0);
        let s = layer((p + way * speed * 2.0 + lean * speed) * fit + f32(k) * 31.7, t, f.params.w, fit / unit(f));
        color = lit(color, f.color3.rgb * s.x * (1.4 / speed + 0.5) + hue * s.y * 0.8);
        cells *= 1.75;
        speed *= 0.6;
    }
    return vec4<f32>(color, f.color0.a);
}
