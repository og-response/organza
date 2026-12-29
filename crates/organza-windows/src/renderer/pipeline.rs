//! The shaders, and the states that stay the same for every frame.

use std::ffi::CStr;
use std::{io, ptr};

use organza::scene::{
    KIND_ARC, KIND_GLYPH, KIND_IMAGE, KIND_INSET_SHADOW, KIND_POLY4, KIND_QUAD, KIND_SEGMENT, KIND_SHADOW,
};

use super::gpu::Gpu;
use crate::sys::com::Com;
use crate::sys::d3d::*;

/// The bit of a kind of instance in a set of kinds.
const fn bit(kind: u32) -> u32 {
    1 << kind
}

/// The set of every kind there is.
const EVERY: u32 = 0x3ff;

/// A shader as it is in `shaders`: the bytecode, and what a test makes it from.
pub struct Shader {
    pub code: &'static [u8],
    #[cfg(test)]
    pub name: &'static str,
    /// The kinds a pixel shader draws. 0 for a vertex shader.
    pub kinds: u32,
    /// Whether it is for calls that do not lie along the pixels.
    #[cfg(test)]
    pub turned: bool,
}

macro_rules! shader {
    ($name:literal, $kinds:expr, $turned:literal) => {
        Shader {
            code: include_bytes!(concat!("../shaders/", $name, ".dxbc")),
            #[cfg(test)]
            name: $name,
            kinds: $kinds,
            #[cfg(test)]
            turned: $turned,
        }
    };
}

/// The vertex shaders: for upright calls and for turned ones.
pub static VERTEX: [Shader; 2] = [shader!("place", 0, false), shader!("place_turned", 0, true)];

/// The pixel shaders: for upright calls, for turned ones, and then the narrow
/// ones, which upright calls run on a device whose pixels the CPU shades.
///
/// There a shader with fewer kinds shades a pixel faster. A GPU gains nothing by it, and
/// can lose at each change of the shader: with one for all calls a discrete GPU drew a page of 49
/// of them in a quarter of the time.
pub static PIXEL: [Shader; 6] = [
    shader!("every", EVERY, false),
    shader!("turned", EVERY, true),
    shader!("text", bit(KIND_QUAD) | bit(KIND_GLYPH), false),
    shader!("shadow", bit(KIND_QUAD) | bit(KIND_GLYPH) | bit(KIND_SHADOW), false),
    shader!("line", bit(KIND_QUAD) | bit(KIND_GLYPH) | bit(KIND_SEGMENT) | bit(KIND_POLY4) | bit(KIND_ARC), false),
    shader!("image", bit(KIND_IMAGE), false),
];

/// The indices in [`PIXEL`] of the shader for upright calls and of that for turned ones.
pub const EVERYTHING: usize = 0;
pub const TURNED: usize = 1;
/// The index of the first narrow shader.
const NARROW: usize = 2;

/// The bit of images, which a call of its own draws.
pub const IMAGES: u32 = bit(KIND_IMAGE);

/// The bit of a kind, or every bit for one that this crate does not know.
pub fn kind_bit(kind: u32) -> u32 {
    if kind <= KIND_INSET_SHADOW { bit(kind) } else { EVERY }
}

/// The index in [`PIXEL`] of the shader that draws `kinds` in an upright call, when the
/// first `made` were made: the first narrow one with all of them, or the one with every kind.
fn shader_for(made: usize, kinds: u32) -> usize {
    (NARROW..made).find(|&n| kinds & !PIXEL[n].kinds == 0).unwrap_or(EVERYTHING)
}

/// The shaders and the states of a device.
pub struct Pipelines {
    pub vertex: Vec<Com<ID3D11VertexShader>>,
    pub pixel: Vec<Com<ID3D11PixelShader>>,
    layout: Com<ID3D11InputLayout>,
    sampler: Com<ID3D11SamplerState>,
    blend: Com<ID3D11BlendState>,
    rasterizer: Com<ID3D11RasterizerState>,
}

/// The fields of an instance, then the corner from the second buffer.
const FIELDS: [(&CStr, u32, u32); 7] = [
    (c"RECT", FORMAT_R32G32B32A32_FLOAT, 0),
    (c"DATA", FORMAT_R32G32B32A32_FLOAT, 16),
    (c"CLIP", FORMAT_R32G32B32A32_FLOAT, 32),
    (c"COLOR", FORMAT_R8G8B8A8_UNORM, 48),
    (c"EDGE", FORMAT_R8G8B8A8_UNORM, 52),
    (c"BORDER", FORMAT_R32_FLOAT, 56),
    (c"KIND", FORMAT_R32_UINT, 60),
];

impl Pipelines {
    /// Makes the shaders of `gpu`, and binds to its context what no frame changes.
    pub fn new(gpu: &Gpu) -> io::Result<Pipelines> {
        let device = &gpu.device;
        let mut vertex = Vec::with_capacity(VERTEX.len());
        for Shader { code, .. } in &VERTEX {
            // SAFETY: the bytecode is as long as said.
            vertex.push(unsafe {
                Com::made("CreateVertexShader", |out| {
                    device.CreateVertexShader(code.as_ptr().cast(), code.len(), ptr::null_mut(), out)
                })
            }?);
        }
        let shaders = &PIXEL[..if gpu.software { PIXEL.len() } else { NARROW }];
        let mut pixel = Vec::with_capacity(shaders.len());
        for Shader { code, .. } in shaders {
            // SAFETY: as above.
            pixel.push(unsafe {
                Com::made("CreatePixelShader", |out| {
                    device.CreatePixelShader(code.as_ptr().cast(), code.len(), ptr::null_mut(), out)
                })
            }?);
        }
        let pipelines = Pipelines {
            vertex,
            pixel,
            layout: input_layout(gpu)?,
            sampler: sampler(gpu)?,
            blend: blend(gpu)?,
            rasterizer: rasterizer(gpu)?,
        };
        pipelines.bind_states(gpu);
        Ok(pipelines)
    }

    /// The index of the shader that draws `kinds` in an upright call.
    pub fn shader_for(&self, kinds: u32) -> usize {
        shader_for(self.pixel.len(), kinds)
    }

    /// Binds what no frame changes to the context of `gpu`.
    pub fn bind_states(&self, gpu: &Gpu) {
        let context = &gpu.context;
        // SAFETY: the objects are of this device, and the context holds on to what is bound.
        unsafe {
            context.IASetInputLayout(self.layout.as_ptr());
            context.IASetPrimitiveTopology(TRIANGLE_STRIP);
            context.PSSetSamplers(0, 1, &self.sampler.as_ptr().cast_const());
            context.OMSetBlendState(self.blend.as_ptr(), ptr::null(), u32::MAX);
            context.RSSetState(self.rasterizer.as_ptr());
        }
    }
}

/// The fields of an instance from the first buffer, and the corner from the second.
fn input_layout(gpu: &Gpu) -> io::Result<Com<ID3D11InputLayout>> {
    let field = |(name, format, offset): (&'static CStr, u32, u32)| FieldDesc {
        name: name.as_ptr(),
        index: 0,
        format,
        slot: 0,
        offset,
        step: PER_INSTANCE,
        rate: 1,
    };
    let mut fields: Vec<FieldDesc> = FIELDS.into_iter().map(field).collect();
    fields.push(FieldDesc { slot: 1, step: PER_VERTEX, rate: 0, ..field((c"CORNER", FORMAT_R32_UINT, 0)) });
    let (code, count) = (VERTEX[0].code, fields.len() as u32);
    // SAFETY: the fields are as many as said and their names live on. Both vertex shaders have the inputs of the first.
    let made = unsafe {
        Com::made("CreateInputLayout", |out| {
            gpu.device.CreateInputLayout(fields.as_ptr(), count, code.as_ptr().cast(), code.len(), out)
        })
    };
    Ok(made?)
}

/// Reads a texture between its texels, and outside of it its edge.
fn sampler(gpu: &Gpu) -> io::Result<Com<ID3D11SamplerState>> {
    let desc = SamplerDesc {
        filter: FILTER_LINEAR,
        address: [ADDRESS_CLAMP; 3],
        max_anisotropy: 1,
        comparison: COMPARISON_NEVER,
        max_lod: f32::MAX,
        ..Default::default()
    };
    // SAFETY: the description is whole.
    Ok(unsafe { Com::made("CreateSamplerState", |out| gpu.device.CreateSamplerState(&desc, out)) }?)
}

/// Lays premultiplied colours over what is there.
fn blend(gpu: &Gpu) -> io::Result<Com<ID3D11BlendState>> {
    let mut desc = BlendDesc::default();
    desc.targets[0] = TargetBlend {
        enable: 1,
        source: BLEND_ONE,
        target: BLEND_INV_SRC_ALPHA,
        op: BLEND_OP_ADD,
        source_alpha: BLEND_ONE,
        target_alpha: BLEND_INV_SRC_ALPHA,
        op_alpha: BLEND_OP_ADD,
        write: 0xf,
    };
    // SAFETY: the description is whole.
    Ok(unsafe { Com::made("CreateBlendState", |out| gpu.device.CreateBlendState(&desc, out)) }?)
}

/// Fills triangles that face any way, inside the scissor.
fn rasterizer(gpu: &Gpu) -> io::Result<Com<ID3D11RasterizerState>> {
    let desc = RasterizerDesc { fill: FILL_SOLID, cull: CULL_NONE, depth_clip: 1, scissor: 1, ..Default::default() };
    // SAFETY: the description is whole.
    Ok(unsafe { Com::made("CreateRasterizerState", |out| gpu.device.CreateRasterizerState(&desc, out)) }?)
}

#[cfg(test)]
mod tests;
