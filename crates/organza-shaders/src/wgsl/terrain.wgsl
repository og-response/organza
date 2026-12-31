// The lines of a map of hills that slowly change, and that rise under the pointer. The first colour is the ground, the
// others the lines from the valleys up. The detail is how many lines there are.

fn paint(f: Fill) -> vec4<f32> {
    let t = f.moment.x * 0.045;
    let p = middle(f);
    let apart = p - pointer(f);
    let q = p * 1.35 + vec2<f32>(t * 0.6, -t * 0.4);
    var h = noise(q + vec2<f32>(0.0, t)) * 0.62 + noise(turned(q, 0.7) * 2.1 + 9.0 - t * 0.8) * 0.26
        + noise(turned(q, 1.9) * 4.3 + 31.0) * 0.06;
    h = h * f.params.y + 0.42 * f.moment.w * exp(-dot(apart, apart) * 11.0);
    let level = h * 11.0 * max(f.params.w, 0.1);
    let steep = max(fwidth(level), 1e-4);
    let nearest = round(level);
    let away = abs(level - nearest) / steep / f.box.w;
    // Every fifth line is thicker, as on a map.
    let main = 1.0 - step(0.5, abs(nearest - 5.0 * round(nearest / 5.0)));
    let line = saturate((mix(0.50, 0.95, main) - away) * f.box.w + 0.5);
    // Lines that would run into each other fade.
    let room = smoothstep(0.75, 0.25, steep);
    let height = saturate(h * 0.75 + 0.5);
    let hue = blend(blend(f.color1, f.color2, height * 2.0 - 0.35), f.color3, height * 2.0 - 1.05);
    let ground = lit(f.color0.rgb, hue.rgb * hue.rgb * (0.03 + 0.16 * height * height * height));
    let ink = line * room * mix(0.42, 0.95, main) * (0.35 + 0.65 * height) * hue.a;
    let glow = exp(-away * 0.55) * main * room * 0.16 * height;
    return vec4<f32>(mix(lit(ground, hue.rgb * glow), hue.rgb, ink), max(f.color0.a, ink));
}
