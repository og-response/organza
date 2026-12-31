// Liquid metal. Its surface mirrors a room of soft lamps, whose colours are the four from dark to bright. The detail is
// how much colour the edges of a mirrored lamp have.

fn surface(p: vec2<f32>, t: f32) -> f32 {
    var q = p;
    q += 0.30 * vec2<f32>(sin(q.y * 2.3 + t * 0.8), cos(q.x * 1.9 - t * 0.7));
    q += 0.17 * vec2<f32>(sin(q.y * 4.1 - t * 0.9 + 1.3), cos(q.x * 3.7 + t * 0.6 + 0.7));
    q += 0.09 * vec2<f32>(sin(q.y * 7.7 + t * 0.7), cos(q.x * 8.3 - t * 0.5));
    return sin(q.x * 2.7 + q.y * 1.1) * 0.5 + cos(q.y * 3.1 - q.x * 0.7 + t * 0.3) * 0.5;
}

// The light that comes from the direction `n`, from 0 to 1.
fn room(n: vec3<f32>) -> f32 {
    let up = -n.y * 0.8 - n.x * 0.35;
    let window = smoothstep(0.10, 0.26, up) * (1.0 - smoothstep(0.52, 0.66, up));
    let sky = smoothstep(0.55, 1.05, up) * 0.55;
    let floor_ = smoothstep(-0.20, -0.75, up) * 0.42;
    let strip = smoothstep(0.05, 0.0, abs(up + 0.42)) * 0.55;
    return saturate(0.10 + 0.80 * window + sky + floor_ + strip);
}

fn paint(f: Fill) -> vec4<f32> {
    let t = f.moment.x * 0.55;
    let p = middle(f) * 1.45;
    let apart = p - pointer(f) * 1.45;
    let dent = exp(-dot(apart, apart) * 7.0) * f.moment.w;
    let e = 0.008;
    let h = surface(p, t);
    let slope_x = (surface(p + vec2<f32>(e, 0.0), t) - h) / e;
    let slope_y = (surface(p + vec2<f32>(0.0, e), t) - h) / e;
    let tilt = (vec2<f32>(-slope_x, -slope_y) * 0.40 - apart * dent * 3.5) * f.params.y;
    let n = normalize(vec3<f32>(tilt, 1.0));
    // The way to the eye, mirrored.
    let mirror = vec3<f32>(2.0 * n.z * n.xy, 2.0 * n.z * n.z - 1.0);
    let split = 0.016 * f.params.w;
    let light = vec3<f32>(
        room(mirror + vec3<f32>(0.0, split, 0.0)), room(mirror), room(mirror - vec3<f32>(0.0, split, 0.0))
    );
    let rim = pow(1.0 - n.z, 3.0) * 0.5;
    let base = vec3<f32>(palette(f, light.x + rim).r, palette(f, light.y + rim).g, palette(f, light.z + rim).b);
    return vec4<f32>(base, palette(f, light.y).a);
}
