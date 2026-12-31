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
    // Where a step along the x axis of a turned call's layer goes, and one along its y axis.
    turn: vec4<f32>,
    // For a call that stands in depth: what a step along each axis adds to the distance
    // from the eye, the distance of the layer's origin, and 1. Else 0, 0, 1 and 0.
    warp: vec4<f32>,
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
    // The size of the box, its corner radius, and device pixels per pixel of the box: 0 for a call that stands in depth.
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

// The next two are those of the other shader.
fn distance_at(world: vec2<f32>) -> f32 {
    let away = world.x * call.warp.x + world.y * call.warp.y + call.warp.z;
    return select(away, 1e-5, abs(away) < 1e-5);
}

fn pixel_at(world: vec2<f32>) -> vec2<f32> {
    let away = max(distance_at(world), 1e-3);
    let at = (call.place.xy + world.x * call.turn.xy + world.y * call.turn.zw) / away;
    let along_x = (call.turn.xy - at * call.warp.x) / away;
    let along_y = (call.turn.zw - at * call.warp.y) / away;
    let area = max(abs(along_x.x * along_y.y - along_x.y * along_y.x), 1e-6);
    let pixel = vec2<f32>(length(along_y), length(along_x)) / (area * call.target_size.z);
    return min(pixel, vec2<f32>(64.0));
}

@vertex
fn place_fill_turned(i: Halves) -> Fill {
    let corner = vec2<f32>(f32(i.corner & 1u), f32((i.corner >> 1u) & 1u));
    let zoom = call.place.z;
    let scale = call.target_size.z;
    // The edges do not lie along the pixels, so the smoothed half of one is outside of the box.
    let deep = call.warp.w > 0.0;
    var pad = vec2<f32>(1.0 / (scale * zoom));
    if (deep) {
        pad = pixel_at(i.rect.xy + corner * i.rect.zw);
    }
    if (any(i.rect.zw <= vec2<f32>(0.0))) {
        pad = vec2<f32>(0.0);
    }
    let local = corner * (i.rect.zw + 2.0 * pad) - pad;
    let world = i.rect.xy + local;
    let turned = (world.x * call.turn.xy + world.y * call.turn.zw) * zoom;
    let cut = vec4<f32>(max(i.clip.xy, call.cut.xy), min(i.clip.zw, call.cut.zw));
    if (!deep) {
        return filled(i, local, (call.place.xy + turned) * scale, cut);
    }
    // The place over the distance from the eye. The target gets both, so that all between the corners is seen in depth too.
    let away = distance_at(world);
    var o = filled(i, local, (call.place.xy + turned) * scale / away, cut);
    o.pos = vec4<f32>(o.pos.xy * away, 0.0, away);
    // The scale is another one at each pixel, so the fragment shader works it out.
    o.box.w = 0.0;
    return o;
}
