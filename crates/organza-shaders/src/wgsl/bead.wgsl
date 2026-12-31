// A ball of glass in which colours flow, on a clear ground, with its light around it. The strength is how loud it is: its
// skin ripples, and it grows and shines. The detail is how much the colours are wound up.

fn paint(f: Fill) -> vec4<f32> {
    let t = f.moment.x;
    let loud = clamp(f.params.y, 0.0, 1.5);
    let half = 0.5 * min(f.box.x, f.box.y) * max(f.params.x, 0.01);
    let p = (f.at - 0.5 * f.box.xy) / half;
    let far = length(p);
    let way = p / max(far, 1e-4);
    // Noise on a circle has no seam where the angle starts anew.
    let wave = noise(way * 0.75 + vec2<f32>(t * 0.5, 3.1)) + 0.35 * noise(way * 1.5 + vec2<f32>(7.7, -t * 0.8));
    let edge = 0.6 * (1.0 + 0.11 * loud + (0.05 + 0.16 * loud) * wave);
    let inside = far / edge;

    // Glass bends what is behind it: more so near the edge.
    let lens = p / edge * (1.0 - 0.38 * sqrt(max(1.0 - inside * inside, 0.0)));
    let wound = turned(lens, f.params.w * (1.0 - inside) * 2.6);
    let q = wound * 0.62 + vec2<f32>(0.0, t * 0.13);
    let fold = vec2<f32>(noise(q + vec2<f32>(t * 0.23, 1.7)), noise(q + vec2<f32>(5.2, -t * 0.2)));
    let flow = noise(q * 0.8 + fold * 0.9 + vec2<f32>(-t * 0.14, 9.4));
    let veil = noise(q * 1.1 - fold * 1.1 + vec2<f32>(3.3, t * 0.17));
    var ink = palette(f, 0.42 + 0.8 * flow + 0.3 * veil).rgb;
    // The louder it is, the more light comes from within.
    ink = lit(ink, mix(f.color2.rgb, f.color3.rgb, 0.5) * loud * 0.55 * exp(-inside * inside * 3.0));

    // The light comes from above on the left, and some of it shines through on the other side.
    let n = vec3<f32>(p / edge, sqrt(max(1.0 - inside * inside, 0.0)));
    let light = normalize(vec3<f32>(-0.45, -0.65, 0.62));
    let facing = dot(n, light);
    ink = ink * (0.62 + 0.45 * smoothstep(-0.6, 0.9, facing));
    let rim = pow(1.0 - n.z, 3.0);
    ink = lit(ink, mix(f.color2.rgb, f.color3.rgb, 0.5) * rim * (0.35 + 0.9 * smoothstep(0.2, -0.9, facing)));
    let shine = pow(max(facing, 0.0), 26.0) * 0.55 + pow(max(facing, 0.0), 160.0) * 0.7;
    ink = lit(ink, vec3<f32>(shine));

    // One pixel of the box is this much of the ball.
    let soft = 1.0 / max(half * f.box.w, 1.0);
    let body = saturate(0.5 + (edge - far) / soft);
    // The light around it ends before the box does.
    let out = max(far - edge, 0.0);
    let glow = exp(-out * (9.0 - 3.5 * min(loud, 1.0))) * (0.16 + 0.42 * min(loud, 1.0)) * smoothstep(1.0, 0.72, far);
    let halo = blend(f.color1, f.color2, 0.5 + 0.5 * noise(way * 0.9 + t * 0.3)).rgb;
    let alpha = body + glow * (1.0 - body);
    return vec4<f32>((ink * body + halo * glow * (1.0 - body)) / max(alpha, 1e-4), alpha);
}
