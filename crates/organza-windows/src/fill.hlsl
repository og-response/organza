// Where the box of a shader of its own lies: the vertex shader that goes with the pixel shaders of `organza::Shader`,
// whose input is `Pixel` here. The same as fill.wgsl of organza-linux and fill.metal of organza-macos. Both halves of
// the box come as one instance.
//
// The renderer runs the bytecode in `shaders`, which a test makes from this file. `TURNED` is defined for the calls that
// do not lie along the pixels.

cbuffer Frame : register(b0) {
    float4 target;
    float4 atlas;
};

// Five to a draw call, as in shader.hlsl.
Buffer<float4> calls : register(t0);

struct Halves {
    float4 rect : RECT;
    // The time, the pointer, and in one number how near that is, from 0 to 255, and half the opacity.
    float4 moment : DATA;
    float4 clip : CLIP;
    float4 color0 : COLOR0;
    float4 color1 : COLOR1;
    float radius : RADIUS;
    float4 params : PARAMS;
    float4 color2 : COLOR2;
    float4 color3 : COLOR3;
    // How much a transform scales the box.
    float scale : SCALE;
    // The index of the draw call times four, and the corner.
    uint corner : CORNER;
};

// The names and the order are those that the pixel shaders have.
struct Pixel {
    // Where the pixel is, from the corner of the box, in its own pixels.
    float2 at : LOC0;
    // The size of the box, its corner radius, and device pixels per pixel of the box: 0 for a call that stands in depth.
    nointerpolation float4 box : LOC1;
    // The time, the pointer in the box, and how near that is, from 0 to 1.
    nointerpolation float4 moment : LOC2;
    nointerpolation float4 params : LOC3;
    nointerpolation float4 color0 : LOC4;
    nointerpolation float4 color1 : LOC5;
    nointerpolation float4 color2 : LOC6;
    nointerpolation float4 color3 : LOC7;
    // What the box is cut to, as the corners of that.
    nointerpolation float4 cut : LOC8;
    nointerpolation float opacity : LOC9;
    float4 pos : SV_Position;
};

#ifdef TURNED
// The next two are those of shader.hlsl.
float distance_at(float2 world, float4 warp) {
    float away = world.x * warp.x + world.y * warp.y + warp.z;
    return abs(away) < 1e-5 ? 1e-5 : away;
}

float2 pixel_at(float2 world, float2 origin, float4 turn, float4 warp) {
    float away = max(distance_at(world, warp), 1e-3);
    float2 at = (origin + world.x * turn.xy + world.y * turn.zw) / away;
    float2 along_x = (turn.xy - at * warp.x) / away;
    float2 along_y = (turn.zw - at * warp.y) / away;
    float area = max(abs(along_x.x * along_y.y - along_x.y * along_y.x), 1e-6);
    return min(float2(length(along_y), length(along_x)) / (area * target.z), 64.0);
}
#endif

Pixel vs_fill(Halves i) {
    uint call = (i.corner >> 2u) * 5u;
    float2 corner = float2(float(i.corner & 1u), float((i.corner >> 1u) & 1u));
    float4 place = calls.Load(int(call));
    float zoom = place.z;
    float scale = target.z;
    float px = 1.0 / (scale * zoom);
#ifdef TURNED
    float4 cut = calls.Load(int(call + 2u));
    float4 turn = calls.Load(int(call + 3u));
    float4 warp = calls.Load(int(call + 4u));
    bool deep = warp.w > 0.0;
    // The edges do not lie along the pixels, so the smoothed half of one is outside of the box.
    float2 pad = px;
    if (deep) {
        pad = pixel_at(i.rect.xy + corner * i.rect.zw, place.xy, turn, warp);
    }
    pad = all(i.rect.zw > 0.0) ? pad : 0.0;
    float2 local = corner * (i.rect.zw + 2.0 * pad) - pad;
    float2 world = i.rect.xy + local;
    float2 placed = (world.x * turn.xy + world.y * turn.zw) * zoom;
    float2 p = (place.xy + placed) * scale;
    float away = deep ? distance_at(world, warp) : 1.0;
    if (deep) {
        p /= away;
    }
    cut = float4(max(i.clip.xy, cut.xy), min(i.clip.zw, cut.zw));
#else
    // The box is cut to the clips here, as in the other shader.
    float4 bounds = calls.Load(int(call + 1u));
    float2 lo = (place.xy + i.rect.xy * zoom) * scale;
    float2 hi = (place.xy + (i.rect.xy + i.rect.zw) * zoom) * scale;
    float4 clip = ceil((place.xyxy + i.clip * zoom) * scale - 0.5);
    float2 first = max(clip.xy, bounds.xy);
    float2 last = max(min(clip.zw, bounds.zw), first);
    float2 whole = corner > 0.0 ? hi : lo;
    float2 p = clamp(whole, first, last);
    float2 local = corner * i.rect.zw + (p - whole) * px;
    float4 cut = float4(-1e7, -1e7, 1e7, 1e7);
#endif
    Pixel o;
    o.pos = float4(p.x / target.x * 2.0 - 1.0, 1.0 - p.y / target.y * 2.0, 0.0, 1.0);
    o.at = local / i.scale;
    o.box = float4(i.rect.zw / i.scale, i.radius, scale * zoom * i.scale);
    float near_ = floor(i.moment.w);
    o.moment = float4(i.moment.xyz, near_ / 255.0);
    o.params = i.params;
    o.color0 = i.color0;
    o.color1 = i.color1;
    o.color2 = i.color2;
    o.color3 = i.color3;
    o.cut = (cut - i.rect.xyxy) / i.scale;
    o.opacity = (i.moment.w - near_) * 2.0 * place.w;
#ifdef TURNED
    if (deep) {
        // The place and the distance from the eye, so that all between the corners is seen in depth too.
        o.pos = float4(o.pos.xy * away, 0.0, away);
        // The scale is another one at each pixel, so the pixel shader works it out.
        o.box.w = 0.0;
    }
#endif
    return o;
}
