// Sunlight on the floor of shallow water. The colours go from the deep to the light. The detail is how thin the net of
// light is. The pointer makes rings.

// A net of light: 1 on the borders between the cells of some floating points, and less within them.
fn net(p: vec2<f32>, t: f32) -> f32 {
    let cell = floor(p);
    let q = p - cell;
    var nearest = 8.0;
    var second = 8.0;
    for (var k = 0; k < 9; k += 1) {
        let by = vec2<f32>(f32(k % 3), f32(k / 3)) - 1.0;
        let lot = chances(cell + by) * TAU;
        let apart = by + 0.5 + 0.38 * sin(lot + t * vec2<f32>(0.9, 1.1)) - q;
        let away = length(apart);
        second = min(second, max(away, nearest));
        nearest = min(nearest, away);
    }
    // Knots, far from every point, are the brightest.
    return exp(-(second - nearest) * 5.5) * (0.45 + 0.75 * nearest);
}

fn paint(f: Fill) -> vec4<f32> {
    let t = f.moment.x * 0.9;
    var p = middle(f) * 4.4;
    let apart = f.at - f.moment.yz;
    let away = length(apart);
    let ring = sin(away * 0.085 - f.moment.x * 5.0) * exp(-away / 110.0) * smoothstep(0.0, 45.0, away) * f.moment.w;
    p += apart / max(away, 1.0) * ring * 0.16;
    // Waves bend the net, so that no line of it is straight.
    p += 0.24 * vec2<f32>(sin(p.y * 1.9 + t * 0.7), cos(p.x * 1.7 - t * 0.6)) + 0.20 * noise(p * 0.9 + t * 0.2);
    let one = net(p, t);
    let two = net(turned(p, 0.8) * 1.45 + 7.0, t * 1.15);
    let light = one * 0.80 + two * 0.45 + one * two * 0.5;
    let sharp = 2.0 * max(f.params.w, 0.1);
    // Water parts the colours a little at the border of the light.
    let net_ = pow(vec3<f32>(saturate(light * 1.02)), vec3<f32>(sharp * 1.12, sharp, sharp * 0.90));
    let far = smoothstep(0.0, 1.0, light);
    let depth = 0.5 + 0.5 * noise(p * 0.25 + t * 0.03);
    let slant = 1.0 - f.at.y / f.box.y;
    let base = palette(f, 0.06 + 0.30 * depth + 0.24 * slant + 0.16 * far).rgb;
    let sun = net_ * f.color3.rgb * (0.65 + 0.75 * slant);
    return vec4<f32>(lit(base, (sun * 1.3 + max(ring, 0.0) * 0.12) * f.params.y), f.color0.a);
}
