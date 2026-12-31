// Shafts of light that fall from above, with dust in them. The first colour is the dark, the others the light from the
// middle outwards. The detail is how much dust there is. The light leans to the pointer.

fn dust(at: vec2<f32>, t: f32, cell_size: f32, seed: f32) -> f32 {
    let q = at + vec2<f32>(sin(t * 0.31 + seed) * 22.0 + t * 3.0, t * (5.0 + seed));
    let cell = floor(q / cell_size);
    let lot = chances(cell + seed * 17.0);
    let apart = q - (cell + 0.2 + 0.6 * lot) * cell_size;
    let life = 0.5 + 0.5 * sin(t * (0.6 + lot.x) + lot.y * TAU);
    return smoothstep(1.5 + lot.y, 0.0, length(apart)) * life * step(0.45, chance(cell + seed));
}

fn paint(f: Fill) -> vec4<f32> {
    let t = f.moment.x;
    let u = unit(f);
    let lean = (f.moment.y / f.box.x - 0.5) * f.moment.w;
    let source = vec2<f32>(f.box.x * (0.5 + 0.12 * sin(t * 0.11) + 0.16 * lean), -0.42 * f.box.y);
    let ray = f.at - source;
    let far = length(ray) / u;
    let angle = atan2(ray.x, ray.y) - lean * 0.25;
    let wide = noise(vec2<f32>(angle * 5.0 + t * 0.05, t * 0.10));
    let thin = noise(vec2<f32>(angle * 15.0 - t * 0.09, t * 0.16 + 5.0));
    let hair = noise(vec2<f32>(angle * 43.0 + t * 0.12, t * 0.21 + 11.0));
    let shaft = saturate(0.34 + 0.52 * wide + 0.30 * thin + 0.12 * hair);
    let cone = exp(-angle * angle * 2.6);
    let fade = exp(-far * 1.05) * 2.1;
    let light = shaft * shaft * cone * fade * f.params.y;
    let hue = blend(blend(f.color3, f.color2, far * 0.9 - 0.15), f.color1, far * 0.9 - 0.75 + abs(angle) * 0.5);
    let haze = exp(-far * 1.9) * 0.55 * f.params.y;
    var color = lit(f.color0.rgb, hue.rgb * hue.rgb * (light * 2.1 + haze * 0.6));
    let specks = dust(f.at, t, 46.0, 1.0) + 0.7 * dust(f.at, t * 0.7, 31.0, 4.0);
    color = lit(color, f.color3.rgb * specks * f.params.w * (0.08 + light * 1.3));
    return vec4<f32>(color, f.color0.a);
}
