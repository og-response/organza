// Threads of light that swing together and pass over each other. The first colour is the ground, the others go from the
// first thread to the last. The detail is how thick a thread is. The pointer plucks them.

fn paint(f: Fill) -> vec4<f32> {
    let t = f.moment.x * 0.5;
    let u = unit(f);
    let p = middle(f);
    let at = pointer(f);
    let pull = f.moment.w * exp(-pow((p.x - at.x) * 3.2, 2.0));
    let ends = smoothstep(0.0, 0.18, f.at.x / f.box.x) * smoothstep(1.0, 0.82, f.at.x / f.box.x);
    var light = vec3<f32>(0.0);
    let thick = max(f.params.w, 0.1);
    for (var k = 0; k < 26; k += 1) {
        let s = f32(k) / 25.0;
        let phase = s * 2.6;
        let swing = sin(p.x * 2.3 + t * 0.9 + phase) * 0.17 + sin(p.x * 4.1 - t * 0.7 + phase * 1.7) * 0.075
            + sin(p.x * 1.1 - t * 0.5 + phase * 0.6) * 0.12;
        let slope = cos(p.x * 2.3 + t * 0.9 + phase) * 0.391 + cos(p.x * 4.1 - t * 0.7 + phase * 1.7) * 0.3075
            + cos(p.x * 1.1 - t * 0.5 + phase * 0.6) * 0.132;
        let spread = (s - 0.5) * (0.34 + 0.20 * sin(p.x * 1.3 + t * 0.4));
        var y = swing * f.params.y + spread;
        y += (at.y - y) * pull * exp(-pow((at.y - y) * 3.0, 2.0)) * 0.55;
        // Across the thread, and not straight down.
        let away = abs(p.y - y) * u / sqrt(1.0 + slope * slope * f.params.y * f.params.y);
        let core = saturate((0.55 * thick - away) * f.box.w + 0.5);
        let glow = 0.9 * thick / (away * away * 0.22 + 2.4 * thick);
        let hue = blend(blend(f.color1, f.color2, s * 2.0), f.color3, s * 2.0 - 1.0).rgb;
        let beat = 0.35 + 0.95 * (0.5 + 0.5 * sin(p.x * 3.0 - t * 1.6 + s * 9.0));
        light += hue * sqrt(hue) * (core * 1.5 + glow * 0.30) * beat;
    }
    let ground = f.color0.rgb * (1.0 + 0.3 * (0.5 - f.at.y / f.box.y));
    return vec4<f32>(lit(ground, light * ends * 1.15), f.color0.a);
}
