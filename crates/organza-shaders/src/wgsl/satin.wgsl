// Satin in slow folds. The cloth is a height; its slope gives the light. The detail is how well its threads are seen.

fn cloth(p: vec2<f32>, t: f32) -> f32 {
    var q = p;
    q.x += 0.42 * sin(q.y * 1.5 + t * 0.7) + 0.16 * sin(q.y * 3.7 - t * 0.9 + 1.7);
    q.y += 0.30 * sin(q.x * 1.9 - t * 0.5) + 0.10 * sin(q.x * 4.3 + t * 0.8);
    let long = sin(q.x * 4.2 + 0.9 * sin(q.y * 1.3 + t * 0.4));
    let short = sin(q.x * 9.7 + q.y * 1.9 - t * 0.6 + 1.6 * sin(q.y * 2.1));
    return 0.50 * long + 0.20 * short * (0.65 + 0.35 * long);
}

fn paint(f: Fill) -> vec4<f32> {
    let t = f.moment.x * 0.55;
    let p = turned(middle(f) * 1.5, -0.6);
    let e = 0.01;
    let h = cloth(p, t);
    let slope_x = (cloth(p + vec2<f32>(e, 0.0), t) - h) / e;
    let slope_y = (cloth(p + vec2<f32>(0.0, e), t) - h) / e;
    let n = normalize(vec3<f32>(vec2<f32>(-slope_x, -slope_y) * 0.42 * f.params.y, 1.0));
    let light = normalize(vec3<f32>(-0.62, -0.42, 0.66));
    let toward = dot(n, light);
    // Light goes a little round the folds, so that the dark side has shape too.
    let soft = pow(0.5 + 0.5 * toward, 2.2);
    let sheen = pow(saturate(dot(n, normalize(light + vec3<f32>(0.0, 0.0, 1.0)))), 38.0);
    // Cloth shines where it turns away.
    let edge = pow(1.0 - n.z, 1.6) * saturate(toward + 0.35);
    let deep = smoothstep(-0.75, 0.65, h);
    var color = palette(f, soft * (0.45 + 0.42 * deep)).rgb;
    color = lit(color, f.color3.rgb * (0.75 * sheen) + f.color2.rgb * (0.40 * edge));
    let thread = sin((f.at.x + f.at.y * 0.35) * 2.1) * sin((f.at.y - f.at.x * 0.35) * 2.1);
    color *= 1.0 + thread * 0.03 * f.params.w;
    return vec4<f32>(color, palette(f, deep).a);
}
