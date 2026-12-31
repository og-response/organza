// A field of dots that waves run through, and that swell around the pointer. The first colour is the ground. The detail
// is how far apart the dots are: 1 is 22 pixels.

fn swell(p: vec2<f32>, t: f32) -> f32 {
    let one = sin(dot(p, vec2<f32>(4.1, 2.3)) - t * 1.3 + 1.6 * noise(p * 1.4 + t * 0.12));
    let two = sin(dot(p, vec2<f32>(-2.7, 4.9)) - t * 0.9 + 1.2 * noise(p * 1.1 - t * 0.10 + 5.0));
    let ring = sin(length(p - vec2<f32>(0.35, -0.25)) * 9.0 - t * 1.7);
    return (one * 0.45 + two * 0.35 + ring * 0.20) * 0.5 + 0.5;
}

fn paint(f: Fill) -> vec4<f32> {
    let step_ = 22.0 * max(f.params.w, 0.2) * max(f.params.x, 0.05);
    let start = 0.5 * f.box.xy - 0.5 * step_;
    let cell = round((f.at - start) / step_);
    let centre = start + cell * step_;
    let size = sqrt(f.box.x * f.box.y);
    let p = (centre - 0.5 * f.box.xy) / size;
    var h = pow(swell(p, f.moment.x), 1.6) * f.params.y;
    let near = length(centre - f.moment.yz) / 150.0;
    h += f.moment.w * exp(-near * near * 2.2) * 0.9;
    // The dots of a crest rise, and stay in their cells.
    let r = step_ * (0.055 + 0.29 * saturate(h));
    let lift = vec2<f32>(0.0, -step_ * 0.14) * saturate(h);
    let away = length(f.at - centre - lift);
    let dot_ = saturate((r - away) * f.box.w + 0.5);
    // The light around a dot ends where the next cell begins.
    let from_centre = f.at - centre;
    let wide = r * r * 5.0 + 1.0;
    let end = exp(-0.25 * step_ * step_ / wide);
    let glow = max(exp(-dot(from_centre, from_centre) / wide) - end, 0.0) * saturate(h) * 0.42;
    let hue = blend(blend(f.color1, f.color2, h * 1.7 - 0.2), f.color3, h * 1.7 - 0.85);
    let shade = 0.30 + 0.70 * saturate(h * 1.4) ;
    let ground = f.color0.rgb * (1.0 + 0.25 * (0.5 - f.at.y / f.box.y));
    let color = mix(lit(ground, hue.rgb * glow), mix(ground, hue.rgb, shade), dot_ * hue.a);
    return vec4<f32>(color, max(f.color0.a, dot_ * hue.a));
}
