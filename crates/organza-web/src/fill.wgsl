// Where the box of a shader of its own lies: the vertex shaders that go with the fragment shaders of
// `organza::Shader`, whose input is `Fill` in organza-shaders. Both halves of the box come as one instance.
//
// The renderer runs the SPIR-V in `shaders`, which a test makes from this file. `place_fill_turned` is for the calls
// that do not lie along the pixels.
//
// The clip space is that of WebGPU: y grows upwards. A test makes this file from that of organza-linux.

struct Call {
    // The layer's offset in logical pixels, its zoom, and its opacity.
    place: vec4<f32>,
    // The call's clip in whole device pixels, as its corners.
    bounds: vec4<f32>,
    // The cut of a turned call, in layer coordinates, as its corners.
    cut: vec4<f32>,
    // The cosine and sine of the call's angle.
    turn: vec4<f32>,
    // The size of the target in device pixels, and the scale.
    target_size: vec4<f32>,
    atlas: vec4<f32>,
};

@group(2) @binding(0) var<uniform> call: Call;

struct Halves {
    @builtin(vertex_index) corner: u32,
    @location(0) rect: vec4<f32>,
    // The time, the pointer, and in one number how near that is, from 0 to 255, and half the opacity.
    @location(1) moment: vec4<f32>,
    @location(2) clip: vec4<f32>,
    @location(3) color0: vec4<f32>,
    @location(4) color1: vec4<f32>,
    @location(5) radius: f32,
    @location(6) params: vec4<f32>,
    @location(7) color2: vec4<f32>,
    @location(8) color3: vec4<f32>,
    // How much a transform scales the box.
    @location(9) scale: f32,
};

struct Fill {
    @builtin(position) pos: vec4<f32>,
    // Where the pixel is, from the corner of the box, in its own pixels.
    @location(0) at: vec2<f32>,
    // The size of the box, its corner radius, and device pixels per pixel of the box.
    @location(1) @interpolate(flat) box: vec4<f32>,
    // The time, the pointer in the box, and how near that is, from 0 to 1.
    @location(2) @interpolate(flat) moment: vec4<f32>,
    @location(3) @interpolate(flat) params: vec4<f32>,
    @location(4) @interpolate(flat) color0: vec4<f32>,
    @location(5) @interpolate(flat) color1: vec4<f32>,
    @location(6) @interpolate(flat) color2: vec4<f32>,
    @location(7) @interpolate(flat) color3: vec4<f32>,
    // What the box is cut to, as the corners of that.
    @location(8) @interpolate(flat) cut: vec4<f32>,
    @location(9) @interpolate(flat) opacity: f32,
};

// What a pixel gets when the corner of the box lies at `p` of the target, `local` from the box's own.
fn filled(i: Halves, local: vec2<f32>, p: vec2<f32>, cut: vec4<f32>) -> Fill {
    var o: Fill;
    o.pos = vec4<f32>((p / call.target_size.xy * 2.0 - 1.0) * vec2<f32>(1.0, -1.0), 0.0, 1.0);
    o.at = local / i.scale;
    o.box = vec4<f32>(i.rect.zw / i.scale, i.radius, call.target_size.z * call.place.z * i.scale);
    let near = floor(i.moment.w);
    o.moment = vec4<f32>(i.moment.xyz, near / 255.0);
    o.params = i.params;
    o.color0 = i.color0;
    o.color1 = i.color1;
    o.color2 = i.color2;
    o.color3 = i.color3;
    o.cut = (cut - i.rect.xyxy) / i.scale;
    o.opacity = (i.moment.w - near) * 2.0 * call.place.w;
    return o;
}

@vertex
fn place_fill(i: Halves) -> Fill {
    let corner = vec2<f32>(f32(i.corner & 1u), f32((i.corner >> 1u) & 1u));
    let zoom = call.place.z;
    let scale = call.target_size.z;
    // The box is cut to the clips here, as in `place` of the other shader.
    let lo = (call.place.xy + i.rect.xy * zoom) * scale;
    let hi = (call.place.xy + (i.rect.xy + i.rect.zw) * zoom) * scale;
    let clip = ceil((call.place.xyxy + i.clip * zoom) * scale - 0.5);
    let first = max(clip.xy, call.bounds.xy);
    let last = max(min(clip.zw, call.bounds.zw), first);
    let whole = select(lo, hi, corner > vec2<f32>(0.0));
    let p = min(max(whole, first), last);
    let local = corner * i.rect.zw + (p - whole) / (scale * zoom);
    return filled(i, local, p, vec4<f32>(-1e7, -1e7, 1e7, 1e7));
}

@vertex
fn place_fill_turned(i: Halves) -> Fill {
    let corner = vec2<f32>(f32(i.corner & 1u), f32((i.corner >> 1u) & 1u));
    let zoom = call.place.z;
    let scale = call.target_size.z;
    // The edges do not lie along the pixels, so the smoothed half of one is outside of the box.
    let pad = select(1.0 / (scale * zoom), 0.0, any(i.rect.zw <= vec2<f32>(0.0)));
    let local = corner * (i.rect.zw + 2.0 * pad) - pad;
    let world = i.rect.xy + local;
    let turn = call.turn.xy;
    let turned = vec2<f32>(world.x * turn.x - world.y * turn.y, world.x * turn.y + world.y * turn.x) * zoom;
    let cut = vec4<f32>(max(i.clip.xy, call.cut.xy), min(i.clip.zw, call.cut.zw));
    return filled(i, local, (call.place.xy + turned) * scale, cut);
}
