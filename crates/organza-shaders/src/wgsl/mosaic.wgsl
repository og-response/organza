// Small tiles that light up as clouds pass under them, and around the pointer. The first colour is the gap between them.
// The detail is how large a tile is: 1 is 26 pixels.

fn paint(f: Fill) -> vec4<f32> {
    let t = f.moment.x;
    let side = 26.0 * max(f.params.w, 0.2) * max(f.params.x, 0.05);
    let start = 0.5 * f.box.xy;
    let cell = floor((f.at - start) / side);
    let centre = start + (cell + 0.5) * side;
    let p = (centre - start) / sqrt(f.box.x * f.box.y);
    let lot = chances(cell);
    let clouds = cloud(p * 2.2 + vec2<f32>(t * 0.055, -t * 0.035)) + 0.5 * noise(p * 4.5 - t * 0.09);
    // Each tile goes on and off a little before or after its neighbours.
    let own = 0.5 + 0.5 * sin(t * (0.35 + 0.5 * lot.x) + lot.y * TAU);
    var h = smoothstep(-0.32, 0.85, clouds + (own - 0.5) * 0.55) * f.params.y;
    let near = length(centre - f.moment.yz) / 130.0;
    h = saturate(h + f.moment.w * exp(-near * near * 2.0) * (0.45 + 0.4 * own));
    let half = 0.5 * side - 1.25;
    let q = abs(f.at - centre) - half + side * 0.14;
    let edge = length(max(q, vec2<f32>(0.0))) + min(max(q.x, q.y), 0.0) - side * 0.14;
    let tile = saturate(0.5 - edge * f.box.w);
    let hue = blend(blend(f.color1, f.color2, h * 1.8 - 0.15), f.color3, h * 1.8 - 0.85);
    // Glass: lighter at the top, with a thin bright edge.
    let inner = (f.at - centre) / side;
    let glass = 1.0 - 0.32 * (inner.y + 0.5) - 0.12 * inner.x;
    let rim = smoothstep(-1.6, -0.2, edge) * saturate(0.35 - inner.y) * 0.55;
    var color = mix(f.color0.rgb, hue.rgb * glass, 0.09 + 0.91 * h);
    color = lit(color, hue.rgb * rim * (0.12 + h));
    let shine = hue.rgb * hue.rgb * exp(-max(edge, 0.0) * 0.9) * h * h * 0.35;
    return vec4<f32>(mix(lit(f.color0.rgb, shine), color, tile * hue.a), max(f.color0.a, tile * hue.a));
}
