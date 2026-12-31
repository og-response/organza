//! Moving backgrounds for Organza that the GPU draws, for [`El::bg_shader`](organza::El::bg_shader):
//!
//! ```
//! use organza::{El, div, rgb};
//! use organza_shaders::{borealis, bloom};
//!
//! let page: El = div().size_full().bg_shader(borealis().speed(0.6));
//! let card: El = div().size(200.).rounded(16.).bg_shader(bloom().grain(0.3).max_fps(30.));
//! ```
//!
//! The README says how to write another one.
#![forbid(unsafe_code)]

use organza::{Color, Shader, ShaderFill, rgb};

/// The code of a shader for the system it is built for. Of the others it has none, so an app does not carry it.
macro_rules! shader {
    ($id:ident, $name:literal) => {
        static $id: Shader = Shader {
            name: $name,
            #[cfg(not(any(windows, target_vendor = "apple", target_family = "wasm")))]
            spirv: include_bytes!(concat!("spirv/", $name, ".spv")),
            #[cfg(any(windows, target_vendor = "apple", target_family = "wasm"))]
            spirv: &[],
            #[cfg(windows)]
            dxbc: include_bytes!(concat!("dxbc/", $name, ".dxbc")),
            #[cfg(not(windows))]
            dxbc: &[],
            #[cfg(target_vendor = "apple")]
            metal: include_str!(concat!("metal/", $name, ".metal")),
            #[cfg(not(target_vendor = "apple"))]
            metal: "",
            #[cfg(target_family = "wasm")]
            wgsl: include_str!(concat!("web/", $name, ".wgsl")),
            #[cfg(not(target_family = "wasm"))]
            wgsl: "",
        };
    };
}

shader!(SATIN, "satin");
shader!(BOREALIS, "borealis");
shader!(BLOOM, "bloom");
shader!(POND, "pond");
shader!(SKYLIGHT, "skylight");
shader!(DRIFT, "drift");
shader!(MERCURY, "mercury");
shader!(TERRAIN, "terrain");
shader!(STRINGS, "strings");
shader!(DUNE, "dune");
shader!(LAGOON, "lagoon");
shader!(MOSAIC, "mosaic");
shader!(BEAD, "bead");

/// Satin in slow folds, with light that runs over it. Its detail is how well the threads are seen.
pub const fn satin() -> ShaderFill {
    const COLORS: [Color; 4] = [rgb(0x150722), rgb(0x5a2799), rgb(0xa86cf2), rgb(0xf6e9ff)];
    ShaderFill::new(&SATIN, COLORS, [1., 1., 0., 1.])
}

/// Curtains of light over a night sky. The first colour is the night, and the others go up a curtain. Its detail is how many
/// stars there are.
pub const fn borealis() -> ShaderFill {
    const COLORS: [Color; 4] = [rgb(0x07101f), rgb(0x2fe6a0), rgb(0x2aa6e8), rgb(0x9a4dff)];
    ShaderFill::new(&BOREALIS, COLORS, [1., 1., 0., 1.])
}

/// Four colours that flow into each other like ink in water, and make room for the pointer. Its detail is how sharp the
/// borders between them are.
pub const fn bloom() -> ShaderFill {
    const COLORS: [Color; 4] = [rgb(0xff6a3d), rgb(0xffc371), rgb(0xe0457b), rgb(0x4a2be0)];
    ShaderFill::new(&BLOOM, COLORS, [1., 1., 0.12, 1.]).follow_pointer(true)
}

/// A field of dots that waves run through, and that swells around the pointer. The first colour is the ground. Its detail is
/// how far apart the dots are: 1 is 22 pixels.
pub const fn pond() -> ShaderFill {
    const COLORS: [Color; 4] = [rgb(0x0b0f1a), rgb(0x27406e), rgb(0x3f8cff), rgb(0xb8f2ff)];
    ShaderFill::new(&POND, COLORS, [1., 1., 0., 1.]).follow_pointer(true)
}

/// Shafts of light that fall from above, with dust in them, and lean to the pointer. The first colour is the dark, and the
/// others the light from the edges to the middle. Its detail is how much dust there is.
pub const fn skylight() -> ShaderFill {
    const COLORS: [Color; 4] = [rgb(0x090b14), rgb(0x2b4acb), rgb(0x7fa8ff), rgb(0xfff1d6)];
    ShaderFill::new(&SKYLIGHT, COLORS, [1., 1., 0.1, 1.]).follow_pointer(true)
}

/// A flight among the stars, with a nebula behind them, that leans with the pointer. The first colour is space, the second and
/// the third are the nebula, and the last the stars. Its detail is how many stars there are.
pub const fn drift() -> ShaderFill {
    const COLORS: [Color; 4] = [rgb(0x05060f), rgb(0x5a2bd0), rgb(0xd0457b), rgb(0xeaf1ff)];
    ShaderFill::new(&DRIFT, COLORS, [1., 1., 0.1, 1.]).follow_pointer(true)
}

/// Liquid metal that mirrors a room of soft lamps, and dents under the pointer. The colours go from dark to bright. Its
/// detail is how much colour the edges of a mirrored lamp have.
pub const fn mercury() -> ShaderFill {
    const COLORS: [Color; 4] = [rgb(0x07080b), rgb(0x3b4252), rgb(0xa9b4c6), rgb(0xffffff)];
    ShaderFill::new(&MERCURY, COLORS, [1., 1., 0., 1.]).follow_pointer(true)
}

/// The lines of a map of hills that slowly change, and rise under the pointer. The first colour is the ground, and the others
/// the lines from the valleys up. Its detail is how many lines there are.
pub const fn terrain() -> ShaderFill {
    const COLORS: [Color; 4] = [rgb(0x0a1210), rgb(0x1f6b57), rgb(0x39c58f), rgb(0xe9ffd9)];
    ShaderFill::new(&TERRAIN, COLORS, [1., 1., 0., 1.]).follow_pointer(true)
}

/// Threads of light that swing together and pass over each other, and that the pointer plucks. The first colour is the ground.
/// Its detail is how thick a thread is.
pub const fn strings() -> ShaderFill {
    const COLORS: [Color; 4] = [rgb(0x0a0814), rgb(0x3d7bff), rgb(0xb05cff), rgb(0xff6fa8)];
    ShaderFill::new(&STRINGS, COLORS, [1., 1., 0., 1.]).follow_pointer(true)
}

/// Hills of sand one behind the other, each lit along its ridge, with the grain of a film. The colours go from the sky to the
/// light. Its detail is how soft the light on a ridge is.
pub const fn dune() -> ShaderFill {
    const COLORS: [Color; 4] = [rgb(0x2b1b5a), rgb(0xb23a6e), rgb(0xf47a2f), rgb(0xffdf9e)];
    ShaderFill::new(&DUNE, COLORS, [1., 1., 0.35, 1.])
}

/// Sunlight on the floor of shallow water, where the pointer makes rings. The colours go from the deep to the light. Its
/// detail is how thin the net of light is.
pub const fn lagoon() -> ShaderFill {
    const COLORS: [Color; 4] = [rgb(0x04364f), rgb(0x0b7a94), rgb(0x2fc4c4), rgb(0xeafff4)];
    ShaderFill::new(&LAGOON, COLORS, [1., 1., 0., 1.]).follow_pointer(true)
}

/// Small tiles that light up as clouds pass under them, and around the pointer. The first colour is the gap between them. Its
/// detail is how large a tile is: 1 is 26 pixels.
pub const fn mosaic() -> ShaderFill {
    const COLORS: [Color; 4] = [rgb(0x0b0b12), rgb(0x1c1f33), rgb(0x5b5bf0), rgb(0xffa9d6)];
    ShaderFill::new(&MOSAIC, COLORS, [1., 1., 0., 1.]).follow_pointer(true)
}

/// A ball of glass in which four colours flow, with its light around it, on a clear ground: for the face of something that
/// listens and speaks, such as the `voice_bead` of `organza-widgets`. It is as large as the box allows. Its strength is how
/// loud it is, from 0 to 1: its skin ripples, and it grows and shines. Its detail is how much the colours are wound up.
pub const fn bead() -> ShaderFill {
    const COLORS: [Color; 4] = [rgb(0x3a0ca3), rgb(0xe0349a), rgb(0xff7a3d), rgb(0xffe3b8)];
    ShaderFill::new(&BEAD, COLORS, [1., 0., 0., 0.])
}

/// Each of the backgrounds, with its name.
pub const fn all() -> [(&'static str, ShaderFill); 12] {
    [
        ("satin", satin()),
        ("borealis", borealis()),
        ("bloom", bloom()),
        ("pond", pond()),
        ("skylight", skylight()),
        ("drift", drift()),
        ("mercury", mercury()),
        ("terrain", terrain()),
        ("strings", strings()),
        ("dune", dune()),
        ("lagoon", lagoon()),
        ("mosaic", mosaic()),
    ]
}

#[cfg(test)]
mod tests;
