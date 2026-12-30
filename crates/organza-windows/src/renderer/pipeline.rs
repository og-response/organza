//! The shaders, and the states that stay the same for every frame.

use std::ffi::CStr;
use std::{io, ptr};

use organza::scene::{
    KIND_ARC, KIND_BLUR, KIND_GLYPH, KIND_IMAGE, KIND_POLY4, KIND_QUAD, KIND_SEGMENT, KIND_SHADER, KIND_SHADER_MORE,
    KIND_SHADOW, LAST_KIND,
};

use super::gpu::Gpu;
use crate::sys::com::{Com, Failed, HResult};
use crate::sys::d3d::*;

/// The bit of a kind of instance in a set of kinds.
const fn bit(kind: u32) -> u32 {
    1 << kind
}

/// The set of every kind there is.
const EVERY: u32 = (bit(LAST_KIND) << 1) - 1;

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
    /// Its function in the source.
    #[cfg(test)]
    pub entry: &'static CStr,
}

macro_rules! shader {
    ($name:literal, $entry:literal, $kinds:expr, $turned:literal) => {
        Shader {
            code: include_bytes!(concat!("../shaders/", $name, ".dxbc")),
            #[cfg(test)]
            name: $name,
            kinds: $kinds,
            #[cfg(test)]
            turned: $turned,
            #[cfg(test)]
            entry: $entry,
        }
    };
}

/// The vertex shaders: for upright calls and for turned ones.
pub static VERTEX: [Shader; 2] = [shader!("place", c"vs", 0, false), shader!("place_turned", c"vs", 0, true)];

/// The pixel shaders: for upright calls, for turned ones, and then the narrow
/// ones, which upright calls run on a device whose pixels the CPU shades.
///
/// There a shader with fewer kinds shades a pixel faster. A GPU gains nothing by it, and
/// can lose at each change of the shader: with one for all calls a discrete GPU drew a page of 49
/// of them in a quarter of the time.
pub static PIXEL: [Shader; 6] = [
    shader!("every", c"ps", EVERY, false),
    shader!("turned", c"ps", EVERY, true),
    shader!("text", c"ps", bit(KIND_QUAD) | bit(KIND_GLYPH), false),
    shader!("shadow", c"ps", bit(KIND_QUAD) | bit(KIND_GLYPH) | bit(KIND_SHADOW), false),
    shader!(
        "line",
        c"ps",
        bit(KIND_QUAD) | bit(KIND_GLYPH) | bit(KIND_SEGMENT) | bit(KIND_POLY4) | bit(KIND_ARC),
        false
    ),
    shader!("image", c"ps", IMAGES, false),
];

/// The vertex shader and the pixel shader of a step of a blur.
pub static STEP: [Shader; 2] = [shader!("place_step", c"vs_step", 0, false), shader!("step", c"ps_step", 0, false)];

/// The vertex shaders of a box that a shader of its own fills, which are in `fill.hlsl`: for upright calls and for
/// turned ones.
pub static FILL: [Shader; 2] =
    [shader!("place_fill", c"vs_fill", 0, false), shader!("place_fill_turned", c"vs_fill", 0, true)];

/// The indices in [`PIXEL`] of the shader for upright calls and of that for turned ones.
pub const EVERYTHING: usize = 0;
pub const TURNED: usize = 1;
/// The index of the first narrow shader.
const NARROW: usize = 2;

/// The bits of images and of blurred pictures, each of which a call of its own draws.
pub const IMAGES: u32 = bit(KIND_IMAGE) | bit(KIND_BLUR);

/// The bit of a kind, or every bit for one that this crate does not know. None for the box of a shader, which
/// that shader draws and no other.
pub fn kind_bit(kind: u32) -> u32 {
    match kind {
        KIND_SHADER | KIND_SHADER_MORE => 0,
        kind if kind <= LAST_KIND => bit(kind),
        _ => EVERY,
    }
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
    fills: Option<Fills>,
    sampler: Com<ID3D11SamplerState>,
    blend: Com<ID3D11BlendState>,
    rasterizer: Com<ID3D11RasterizerState>,
}

/// What draws the boxes that shaders fill, made when a page has the first.
struct Fills {
    vertex: [Com<ID3D11VertexShader>; 2],
    layout: Com<ID3D11InputLayout>,
    /// `None` for one that the system does not take.
    pixel: Vec<(&'static organza::Shader, Option<Com<ID3D11PixelShader>>)>,
}

/// The fields of the first half of a box that a shader fills, and those of the second, which is the next instance.
const HALVES: [(&CStr, u32, u32, u32); 10] = [
    (c"RECT", 0, FORMAT_R32G32B32A32_FLOAT, 0),
    (c"DATA", 0, FORMAT_R32G32B32A32_FLOAT, 16),
    (c"CLIP", 0, FORMAT_R32G32B32A32_FLOAT, 32),
    (c"COLOR", 0, FORMAT_R8G8B8A8_UNORM, 48),
    (c"COLOR", 1, FORMAT_R8G8B8A8_UNORM, 52),
    (c"RADIUS", 0, FORMAT_R32_FLOAT, 56),
    (c"PARAMS", 0, FORMAT_R32G32B32A32_FLOAT, 16),
    (c"COLOR", 2, FORMAT_R8G8B8A8_UNORM, 48),
    (c"COLOR", 3, FORMAT_R8G8B8A8_UNORM, 52),
    (c"SCALE", 0, FORMAT_R32_FLOAT, 56),
];
/// Which of them is the first of the second half.
const SECOND: usize = 6;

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
        let vertex = VERTEX.iter().map(|shader| gpu.vertex_shader(shader.code)).collect::<io::Result<_>>()?;
        let shaders = &PIXEL[..if gpu.software { PIXEL.len() } else { NARROW }];
        let pixel = shaders.iter().map(|shader| gpu.pixel_shader(shader.code)).collect::<io::Result<_>>()?;
        let pipelines = Pipelines {
            vertex,
            pixel,
            layout: input_layout(gpu)?,
            fills: None,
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

    /// The vertex shader, the pixel shader and the fields of a box that `shader` fills. `None` when that has no code
    /// for this system, or none that the system takes, which is said once.
    pub fn fill(&mut self, gpu: &Gpu, shader: &'static organza::Shader, turned: bool) -> io::Result<Option<FillWith>> {
        if shader.dxbc.is_empty() {
            return Ok(None);
        }
        let fills = match &mut self.fills {
            Some(fills) => fills,
            none => none.insert(Fills {
                vertex: [gpu.vertex_shader(FILL[0].code)?, gpu.vertex_shader(FILL[1].code)?],
                layout: fill_layout(gpu)?,
                pixel: Vec::new(),
            }),
        };
        let at = match fills.pixel.iter().position(|(made, _)| *made == shader) {
            Some(at) => at,
            None => {
                let made = match gpu.pixel_shader(shader.dxbc) {
                    Err(error) if is_refused(&error) => {
                        eprintln!("organza: the shader {} is not drawn: {error}", shader.name);
                        None
                    }
                    made => Some(made?),
                };
                fills.pixel.push((shader, made));
                fills.pixel.len() - 1
            }
        };
        let vertex = fills.vertex[usize::from(turned)].as_ptr();
        let layout = fills.layout.as_ptr();
        Ok(fills.pixel[at].1.as_ref().map(|pixel| FillWith { vertex, pixel: pixel.as_ptr(), layout }))
    }

    /// The fields of an instance of every other call.
    pub fn layout(&self) -> *mut ID3D11InputLayout {
        self.layout.as_ptr()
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

/// Whether the code of a shader is the reason of `error`, and not the GPU or its memory.
fn is_refused(error: &io::Error) -> bool {
    let failed = error.get_ref().and_then(|error| error.downcast_ref::<Failed>());
    failed.is_some_and(|failed| failed.code == HResult::INVALID_ARGUMENT)
}

/// What draws the box of a shader. The pipelines hold on to all of it.
#[derive(Clone, Copy)]
pub struct FillWith {
    pub vertex: *mut ID3D11VertexShader,
    pub pixel: *mut ID3D11PixelShader,
    pub layout: *mut ID3D11InputLayout,
}

/// The fields of an instance from the first buffer, and the corner from the second.
fn input_layout(gpu: &Gpu) -> io::Result<Com<ID3D11InputLayout>> {
    let fields = FIELDS.map(|(name, format, offset)| field(name, 0, format, 0, offset));
    layout(gpu, &fields, VERTEX[0].code)
}

/// The fields of the first half of a box from the first buffer, the corner from the second, and the fields of the
/// second half from the third.
fn fill_layout(gpu: &Gpu) -> io::Result<Com<ID3D11InputLayout>> {
    let mut at = 0;
    let fields = HALVES.map(|(name, index, format, offset)| {
        at += 1;
        field(name, index, format, if at <= SECOND { 0 } else { 2 }, offset)
    });
    layout(gpu, &fields, FILL[0].code)
}

/// The field `name` of an instance.
fn field(name: &'static CStr, index: u32, format: u32, slot: u32, offset: u32) -> FieldDesc {
    FieldDesc { name: name.as_ptr(), index, format, slot, offset, step: PER_INSTANCE, rate: 1 }
}

/// `fields` of an instance, and the corner, for vertex shaders with the inputs of `code`.
fn layout(gpu: &Gpu, fields: &[FieldDesc], code: &[u8]) -> io::Result<Com<ID3D11InputLayout>> {
    let corner = FieldDesc { step: PER_VERTEX, rate: 0, ..field(c"CORNER", 0, FORMAT_R32_UINT, 1, 0) };
    let fields = [fields, &[corner]].concat();
    let count = fields.len() as u32;
    // SAFETY: the fields are as many as said and their names live on. The shader for turned calls has the same inputs.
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
