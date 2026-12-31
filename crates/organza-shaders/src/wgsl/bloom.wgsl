// Four colours that flow into each other like ink in water. The detail is how sharp the borders between them are.

fn paint(f: Fill) -> vec4<f32> {
    let t = f.moment.x * 0.32;
    var p = middle(f);
    // The pointer pushes the colours away.
    let apart = p - pointer(f);
    p += apart * exp(-dot(apart, apart) * 9.0) * 0.55 * f.moment.w;
    let slow = vec2<f32>(noise(p * 1.35 + vec2<f32>(t * 0.5, 3.0)), noise(p * 1.35 + vec2<f32>(7.0, -t * 0.45)));
    let q = p + slow * 0.75 * f.params.y;
    let fine = vec2<f32>(noise(q * 2.1 + vec2<f32>(-t * 0.6, 11.0)), noise(q * 2.1 + vec2<f32>(5.0, t * 0.7)));
    let r = q + fine * 0.26 * f.params.y;
    let sharp = 4.6 * max(f.params.w, 0.05);
    let a = r - vec2<f32>(0.46 * cos(t * 0.9), 0.34 * sin(t * 1.1));
    let b = r - vec2<f32>(0.50 * cos(t * 0.7 + 2.2), 0.36 * sin(t * 0.8 + 1.4));
    let c = r - vec2<f32>(0.48 * cos(t * 0.8 + 4.1), 0.38 * sin(t * 1.0 + 3.6));
    let d = r - vec2<f32>(0.40 * sin(t * 0.6 + 0.6), 0.42 * cos(t * 0.9 + 5.2));
    let w = exp(-sharp * vec4<f32>(dot(a, a), dot(b, b), dot(c, c), dot(d, d)) * 1.6);
    let sum = w.x + w.y + w.z + w.w;
    let rgb = (f.color0.rgb * f.color0.rgb * w.x + f.color1.rgb * f.color1.rgb * w.y + f.color2.rgb * f.color2.rgb * w.z
        + f.color3.rgb * f.color3.rgb * w.w) / sum;
    let alpha = (f.color0.a * w.x + f.color1.a * w.y + f.color2.a * w.z + f.color3.a * w.w) / sum;
    // A soft light where the ink is thick.
    let thick = 0.5 + 0.5 * noise(r * 1.6 + 21.0 + t * 0.3);
    return vec4<f32>(sqrt(rgb) * (0.84 + 0.26 * thick), alpha);
}
