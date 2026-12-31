// Hills of sand one behind the other, each lit along its ridge. The colours go from the sky to the nearest hill. Made
// for a grain of 0.5 or more. The detail is how soft the light on a ridge is.

fn paint(f: Fill) -> vec4<f32> {
    let t = f.moment.x * 0.20;
    let p = middle(f);
    let down = f.at.y / f.box.y;
    let sun = length(p - vec2<f32>(0.32, -0.34));
    var color = blend(f.color0, f.color1, down * 0.9 + 0.10).rgb;
    color = lit(color, f.color3.rgb * exp(-sun * sun * 9.0) * 0.55);
    for (var k = 0; k < 5; k += 1) {
        let s = f32(k) / 4.0;
        let x = p.x * (1.5 - 0.5 * s) + s * 5.3;
        let ridge = sin(x * 1.9 + t * (0.5 + s) + s * 4.0) * 0.105 + sin(x * 3.3 - t * (0.4 + 0.5 * s) + s * 9.0) * 0.040;
        let top = -0.17 + s * 0.44 - ridge * f.params.y;
        let inside = (p.y - top);
        let edge = saturate(inside * unit(f) * f.box.w * 0.5 + 0.5);
        // Light falls off under the ridge, and wind leaves a second soft ridge below.
        let falls = exp(-max(inside, 0.0) * (7.5 - 3.0 * s) / max(f.params.w, 0.05));
        let soft = 0.5 + 0.5 * sin(x * 5.1 + inside * 13.0 - t * 1.1);
        let hill = blend(f.color1, f.color2, 0.25 + 0.75 * s).rgb;
        let shade = hill * (0.42 + 0.26 * soft * falls);
        let bright = lit(shade, blend(f.color2, f.color3, 0.55 - 0.35 * s).rgb * falls * (1.0 - 0.30 * s));
        color = mix(color, bright, edge);
    }
    return vec4<f32>(color, f.color0.a);
}
