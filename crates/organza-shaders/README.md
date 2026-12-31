# organza-shaders

Moving backgrounds for [Organza](https://github.com/og-response/organza) that the GPU draws. Each is a function that gives a
`ShaderFill`, and `El::bg_shader` puts it behind what an element holds:

```rust
use organza::{Color, El, div, rgb};
use organza_shaders::{borealis, satin};

fn cover(page: El) -> El {
    div().size_full().bg_shader(borealis().speed(0.6)).child(page)
}

fn card(accent: Color) -> El {
    let folds = satin().colors([rgb(0x0b0b12), accent.opacity(0.6), accent, rgb(0xffffff)]);
    div().size(200.).rounded(16.).bg_shader(folds.scale(0.6).max_fps(30.))
}
```

| Name | What it shows | The pointer |
| --- | --- | --- |
| `satin` | satin in slow folds | |
| `borealis` | curtains of light over a night sky | |
| `bloom` | four colours that flow into each other | they make room for it |
| `pond` | a field of dots with waves in it | the dots swell |
| `skylight` | shafts of light with dust in them | they lean to it |
| `drift` | stars and a nebula | what is near moves more |
| `mercury` | liquid metal | it dents |
| `terrain` | the lines of a map | a hill rises |
| `strings` | threads of light | it plucks them |
| `dune` | hills of sand | |
| `lagoon` | sunlight on the floor of shallow water | it makes rings |
| `mosaic` | tiles that light up | those around it do |

`cargo run -p organza-desktop --example backgrounds` shows all of them. `bead` is no background but a ball of glass on a clear
ground, which `Theme::voice_bead` of `organza-widgets` moves with a voice. An app carries the code of those that it names, and
only for the system it is built for: 5 to 25 KB each.

## Another one

A shader is one file of WGSL with a function `paint`, which gives the colour of a pixel with straight alpha. What stands in
`src/wgsl/fill.wgsl` is there for it: where the pixel is, the time, the pointer, the colours and numbers of the fill, noise,
and ways to mix colours. The box, its corners, the clip and the opacity are not its business.

```wgsl
fn paint(f: Fill) -> vec4<f32> {
    let p = middle(f);
    let ring = 0.5 + 0.5 * sin(length(p - pointer(f) * f.moment.w) * 40.0 - f.moment.x * 2.0);
    return palette(f, ring);
}
```

1. Write `src/wgsl/ring.wgsl`, and add `shader!(RING, "ring")`, a function `ring()` and its line in `all()` to `src/lib.rs`.
2. `touch src/spirv/ring.spv`, and run `ORGANZA_WRITE_SHADERS=1 cargo test -p organza-shaders` twice. It makes the code for Vulkan,
   Metal and WebGPU, and the HLSL for Windows. The tests compare all of it with the WGSL from then on.
3. On Windows, run `ORGANZA_WRITE_SHADERS=1 cargo test -p organza-shaders --test bytecode`, which makes the bytecode for Direct3D
   with the compiler of the system. Under Wine it works too, with the `d3dcompiler_47.dll` of Microsoft.

Keep the noise to a few calls and loops to a few dozen rounds: the code runs for each pixel of the box in each frame. Look at it
in a small box too, at another scale, and with other colours. An app that has shaders of its own makes a crate like this one, and
gives its code to `organza::Shader`.
