//! Metal: a few pipelines of one shader, per-layer instance buffers that are
//! uploaded only when a layer's version changes, an instanced draw for each run
//! of a plan item's instances that is in view, and before them a pass for the
//! middles of boxes with an opaque fill.

use std::io;
use std::ops::Range;
use std::rc::Rc;

use organza::hash::FastMap;
use organza::scene::{
    Instance, KIND_ARC, KIND_GLYPH, KIND_POLY4, KIND_QUAD, KIND_SEGMENT, KIND_SHADER, KIND_SHADER_MORE, KIND_SHADOW,
    buffer_room,
};
use organza::{Color, ImageId, Shader, Trim, Ui};
use organza_shell::blur::{self, Blur};
use organza_shell::calls::{Mapped, mapped};

use crate::atlas::{self, Atlas, Kind, SharedAtlas};
use crate::blocks::{self, BLOCK, View};
use crate::blur::Blurs;
use crate::sys::block::Block;
use crate::sys::dispatch::Semaphore;
use crate::sys::foundation::{NSError, NSString};
use crate::sys::geometry::{MTLClearColor, MTLScissorRect};
use crate::sys::metal::{
    MTLBlendFactor, MTLBuffer, MTLCommandBuffer, MTLCommandQueue, MTLCompareFunction, MTLDataType,
    MTLDepthStencilDescriptor, MTLDepthStencilState, MTLDevice, MTLFunction, MTLFunctionConstantValues, MTLGPUFamily,
    MTLLibrary, MTLLoadAction, MTLPixelFormat, MTLPrimitiveType, MTLRenderCommandEncoder, MTLRenderPassDescriptor,
    MTLRenderPipelineDescriptor, MTLRenderPipelineState, MTLResourceOptions, MTLStorageMode, MTLStoreAction,
    MTLTexture, MTLTextureDescriptor, MTLTextureUsage,
};
use crate::sys::quartz::{CAMetalDrawable, CAMetalLayer};
use crate::sys::{Object, Retained};

pub const FRAMES_IN_FLIGHT: usize = 3;

/// The bit of a kind of instance in a set of kinds.
const fn bit(kind: u32) -> u32 {
    1 << kind
}

/// The sets of kinds there is a pipeline for, smallest first. A draw call
/// runs the first that holds every kind in its blocks. Its shader has no code
/// for the kinds left out, and a smaller shader shades a pixel faster: boxes
/// and text, which most blocks hold, take about a fifth less GPU time alone.
/// The last holds every kind, and everything else.
const PIPELINE_KINDS: [u32; 4] = [
    bit(KIND_QUAD) | bit(KIND_GLYPH),
    bit(KIND_QUAD) | bit(KIND_GLYPH) | bit(KIND_SHADOW),
    bit(KIND_QUAD) | bit(KIND_GLYPH) | bit(KIND_SEGMENT) | bit(KIND_POLY4) | bit(KIND_ARC),
    u32::MAX,
];

/// In a set of kinds: a box with an opaque fill and a large middle is among
/// the instances. A frame with such a call draws the middles of its opaque
/// boxes in the solid pass first. Past every kind there is.
const SOLID: u32 = 1 << 30;

/// In a set of kinds: the call is turned, so the shader smooths the edge of
/// its cut. Only the pipeline of every kind has that code.
const TURNED: u32 = 1 << 29;

/// The area of a middle, in logical pixels, that is worth a ring or the solid
/// pass: a square of 128. A ring costs four draw calls of its own, and the solid
/// pass a depth test across the whole target.
const LARGE_MIDDLE: f32 = 128. * 128.;

/// The index in [`PIPELINE_KINDS`] of the pipeline that draws `kinds`.
fn pipeline_for(kinds: u32) -> usize {
    let kinds = kinds & !SOLID;
    PIPELINE_KINDS.iter().position(|&p| kinds & !p == 0).unwrap_or(PIPELINE_KINDS.len() - 1)
}

/// Whether the whole middle of `instance` is clear, which blending leaves as
/// it is: a quad with a border and no fill.
fn hollow(instance: &Instance) -> bool {
    instance.kind == KIND_QUAD && instance.color == 0 && instance.border > 0.
}

/// Whether the solid pass draws the middle of `instance`, when its call is
/// neither faded nor turned: a quad with an opaque fill. The shader's `vs_solid` says the same.
fn solid(instance: &Instance) -> bool {
    instance.kind == KIND_QUAD && instance.color >> 24 == 0xff
}

/// The area of the middle of a quad, in logical pixels: inset by its border
/// or its largest corner, as the shader's `middle_inset` insets it, less its
/// last device pixel, which is left out here.
fn middle_area(instance: &Instance) -> f32 {
    let inset = instance.data.iter().fold(instance.border, |a, &r| a.max(r));
    let (w, h) = (instance.rect[2] - 2. * inset, instance.rect[3] - 2. * inset);
    if w > 0. && h > 0. { w * h } else { 0. }
}

/// The kinds of the instances in `range` of `instances`, one bit each, and
/// [`SOLID`] when one is solid with a large middle. A box that a shader of its own fills has a call to itself, so it
/// adds nothing to the calls around it. A kind past 28 has no bit of
/// its own and sets every bit, so it gets the pipeline of every kind. The borders with no fill and a
/// large middle go into `rings`, which holds the indices of those of the whole
/// layer in order.
fn kinds_in(instances: &[Instance], range: Range<u32>, rings: &mut Vec<u32>) -> u32 {
    let (mut kinds, mut ring) = (0, false);
    let is_ring = |instance: &Instance| hollow(instance) && middle_area(instance) >= LARGE_MIDDLE;
    for instance in &instances[range.start as usize..range.end as usize] {
        if matches!(instance.kind, KIND_SHADER | KIND_SHADER_MORE) {
            continue;
        }
        kinds |= if instance.kind < TURNED.trailing_zeros() { 1 << instance.kind } else { u32::MAX };
        if solid(instance) && middle_area(instance) >= LARGE_MIDDLE {
            kinds |= SOLID;
        }
        ring |= is_ring(instance);
    }
    let known = rings.partition_point(|&at| at < range.start)..rings.partition_point(|&at| at < range.end);
    if ring || !known.is_empty() {
        rings.splice(known, range.filter(|&at| is_ring(&instances[at as usize])));
    }
    kinds
}

/// The device pixels whose colour a hollow `instance` leaves as it is, as left,
/// top, right and bottom: inset by its border or its largest corner and one
/// more device pixel, as the shader's `middle_inset` insets it, and then to
/// whole pixels.
fn middle(instance: &Instance, x: f32, y: f32, zoom: f32, scale: f32) -> [usize; 4] {
    let inset = instance.data.iter().fold(instance.border, |a, &r| a.max(r)) * zoom * scale + 1.;
    let [left, top, w, h] = instance.rect;
    let (x0, y0) = ((x + left * zoom) * scale, (y + top * zoom) * scale);
    let (x1, y1) = (x0 + w * zoom * scale, y0 + h * zoom * scale);
    // A cast of a number below 0 gives 0.
    [(x0 + inset).ceil() as usize, (y0 + inset).ceil() as usize, (x1 - inset) as usize, (y1 - inset) as usize]
}

/// The part of `whole` outside `hole`, as four rectangles that do not meet:
/// above, below, left and right. All are left, top, right and bottom. Some may
/// be empty; a hole that is empty or outside leaves `whole` in one or more parts.
fn around(whole: [usize; 4], hole: [usize; 4]) -> [[usize; 4]; 4] {
    let [x0, y0, x1, y1] = whole;
    let (left, right) = (hole[0].clamp(x0, x1), hole[2].clamp(x0, x1));
    let (top, bottom) = (hole[1].clamp(y0, y1), hole[3].clamp(y0, y1));
    if right <= left || bottom <= top {
        return [whole, [0; 4], [0; 4], [0; 4]];
    }
    [[x0, y0, x1, top], [x0, bottom, x1, y1], [x0, top, left, bottom], [right, top, x1, bottom]]
}

/// Cuts the range of a draw call around the borders in `rings`, which are in
/// order: each part is a start, a length and whether it is one ring.
fn parts(start: u32, len: u32, rings: &[u32]) -> impl Iterator<Item = (u32, u32, bool)> {
    let end = start + len;
    let mut rings = rings[rings.partition_point(|&r| r < start)..].iter().copied().take_while(move |&r| r < end);
    let mut ring = rings.next();
    let mut at = start;
    std::iter::from_fn(move || {
        if ring == Some(at) {
            ring = rings.next();
            at += 1;
            return Some((at - 1, 1, true));
        }
        let from = at;
        at = ring.unwrap_or(end);
        (from < at).then_some((from, at - from, false))
    })
}

/// The depth of a pixel no solid middle covers: under every instance's.
const CLEAR_DEPTH: f64 = 0.;

/// The depth numbers there are: those a depth of 16 bits holds, less the one
/// of [`CLEAR_DEPTH`]. Each instance of a call of the solid pass has its own,
/// and each other call has one. A call the numbers do not suffice for is drawn
/// whole in the colour pass, and no solid call comes after the numbers are out.
const DEPTH_NUMBERS: usize = 0xffff;

/// A draw call of the plan, with all it needs, so that the solid pass and
/// the colour pass draw the same.
struct Draw {
    buffer: Retained<MTLBuffer>,
    /// The byte offset of the call's first instance in `buffer`.
    offset: usize,
    len: usize,
    kinds: u32,
    /// Whether the solid pass draws the call's opaque boxes.
    solid: bool,
    scissor: MTLScissorRect,
    uniforms: Uniforms,
    image: Option<Retained<MTLTexture>>,
    /// What fills the call's box, when that is a shader of its own.
    shader: Option<&'static Shader>,
}

/// The pipeline of a box that a shader fills.
struct Fill {
    shader: &'static Shader,
    /// Whether it is for a pass with a depth target.
    has_depth: bool,
    /// `None` when the shader has no code for Metal, or Metal does not take it.
    pipeline: Option<Retained<MTLRenderPipelineState>>,
}

/// One buffer of a layer's instances, and the frame that last drew from it.
struct GpuBuffer {
    buffer: Retained<MTLBuffer>,
    capacity: usize,
    /// The layer version the instances in it have.
    version: u64,
    /// What each [`BLOCK`] of the instances in it covers and holds.
    blocks: Rc<Vec<blocks::Block>>,
    /// The indices of the instances in it that are drawn as rings, in order.
    rings: Rc<Vec<u32>>,
    /// `None` before the first upload.
    last_frame: Option<usize>,
}

/// A layer's instances on the GPU, as a draw call needs them.
#[derive(Clone)]
struct Uploaded {
    buffer: Retained<MTLBuffer>,
    blocks: Rc<Vec<blocks::Block>>,
    rings: Rc<Vec<u32>>,
}

impl GpuBuffer {
    fn uploaded(&self) -> Uploaded {
        Uploaded { buffer: self.buffer.clone(), blocks: self.blocks.clone(), rings: self.rings.clone() }
    }
}

/// The buffers of one layer. A layer that does not change keeps one.
#[derive(Default)]
struct GpuLayer {
    buffers: Vec<GpuBuffer>,
}

/// Whether a frame in flight may still read a buffer last drawn in frame
/// `last`, while frame `frame` is encoded. The semaphore lets at most
/// `FRAMES_IN_FLIGHT` frames run at once, so an older frame has finished.
fn in_flight(last: Option<usize>, frame: usize) -> bool {
    last.is_some_and(|last| last + FRAMES_IN_FLIGHT > frame)
}

/// Whether a buffer drawn in frame `last` is still worth keeping as a spare
/// for a layer that changes often.
fn recent(last: Option<usize>, frame: usize) -> bool {
    last.is_some_and(|last| last + 2 * FRAMES_IN_FLIGHT > frame)
}

/// Notes again what the blocks with an instance in `ranges` cover and hold.
/// The ranges are in order and lie inside `instances`, which are the whole layer.
fn note(instances: &[Instance], ranges: &[Range<u32>], blocks: &mut Vec<blocks::Block>, rings: &mut Vec<u32>) {
    let count = instances.len() as u32;
    blocks.resize(count.div_ceil(BLOCK) as usize, blocks::Block::EMPTY);
    // Two ranges may meet in a block, which is noted once.
    let mut noted = 0;
    for range in ranges {
        for block in noted.max(range.start / BLOCK)..range.end.div_ceil(BLOCK) {
            let whole = block * BLOCK..count.min((block + 1) * BLOCK);
            let kinds = kinds_in(instances, whole.clone(), rings);
            blocks[block as usize] = blocks::Block::of(&instances[whole.start as usize..whole.end as usize], kinds);
        }
        noted = noted.max(range.end.div_ceil(BLOCK));
    }
}

/// Copies the instances in `ranges` into `buffer` at their own indices. The
/// ranges lie inside `instances`.
fn write_ranges(buffer: &MTLBuffer, instances: &[Instance], ranges: &[Range<u32>]) {
    let stride = std::mem::size_of::<Instance>();
    let base = buffer.contents().cast::<u8>();
    for range in ranges {
        let start = range.start as usize;
        // SAFETY: the buffer holds at least as many bytes as `instances`,
        // the range lies inside `instances`, and no frame in flight reads
        // the buffer: the semaphore was waited on for those frames.
        unsafe {
            std::ptr::copy_nonoverlapping(
                instances.as_ptr().add(start).cast::<u8>(),
                base.add(start * stride),
                range.len() * stride,
            );
        }
    }
}

/// Draws a [`Ui`] with Metal. One `Renderer` draws one `Ui` for its whole
/// life: it keeps the GPU buffers of that Ui's layers and its image textures.
pub struct Renderer {
    device: Retained<MTLDevice>,
    queue: Retained<MTLCommandQueue>,
    /// One for each set of kinds in [`PIPELINE_KINDS`]: the first for a
    /// pass with no depth target, the second for one with.
    pipelines: [Vec<Retained<MTLRenderPipelineState>>; 2],
    /// Those of the shaders that fill a box, each made when it is first drawn.
    fills: Vec<Fill>,
    /// The solid pass: the colour and the depth of the middles of opaque boxes.
    solid_pipeline: Retained<MTLRenderPipelineState>,
    /// Keeps the nearest solid middle, and writes its depth.
    depth_write: Retained<MTLDepthStencilState>,
    /// Lets a pixel through unless a solid middle there is its own or nearer.
    depth_test: Retained<MTLDepthStencilState>,
    /// The depth target, the size of the last target drawn. Only the GPU's
    /// tile memory holds it where the GPU can do that.
    depth: Option<Retained<MTLTexture>>,
    /// Mask glyphs, icons: one byte a pixel.
    pub(crate) atlas: SharedAtlas,
    /// Emoji, drawn in their own colours. Made by the first emoji.
    pub(crate) colour: SharedAtlas,
    /// One texture per image in use. Images never change, so each is written once.
    images: FastMap<ImageId, Retained<MTLTexture>>,
    layers: Vec<GpuLayer>,
    /// The memory of a frame's draw calls, empty between frames.
    calls: Vec<Draw>,
    /// The blurs of a frame, each with the number of the call that it comes before.
    blurs: Vec<(usize, Blur)>,
    pub(crate) blurred: Blurs,
    library: Retained<MTLLibrary>,
    /// The memory of the changed ranges of one layer, while it is uploaded.
    ranges: Vec<Range<u32>>,
    /// The targets of a frame's pass. It holds no texture between frames.
    pass: Retained<MTLRenderPassDescriptor>,
    semaphore: Retained<Semaphore>,
    /// What every command buffer runs when the GPU is done with it: the
    /// signal of the semaphore. One block serves every frame.
    done: Retained<Block<*const Object>>,
    /// The number of frames encoded so far.
    frame: usize,
    clear: [f64; 4],
    /// Whether what the page does not cover stays clear, for the glass behind it.
    see_through: bool,
    /// The texture [`Renderer::draw_offscreen`] draws into, kept between frames.
    offscreen: Option<Retained<MTLTexture>>,
    /// The bytes uploaded to instance buffers, for the tests.
    #[cfg(test)]
    written_bytes: usize,
    /// Whether a draw call runs the smallest pipeline for its kinds, whether
    /// borders with no fill are rings, whether the solid pass runs, and whether
    /// a call is cut into the runs in view. Off in the tests that check they
    /// change no pixel.
    #[cfg(test)]
    shortcuts: Shortcuts,
}

/// The shortcuts a test can turn off.
#[cfg(test)]
#[derive(Clone, Copy, Debug)]
struct Shortcuts {
    specialize: bool,
    rings: bool,
    solids: bool,
    runs: bool,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Uniforms {
    a: [f32; 4],
    b: [f32; 4],
    c: [f32; 4],
    cut: [f32; 4],
    turn: [f32; 4],
    warp: [f32; 4],
    across: [f32; 4],
}

/// An error for a Metal call that failed, with the reason Metal gives.
pub(crate) fn metal_error(what: &str, error: &NSError) -> io::Error {
    io::Error::other(format!("{what}: {}", error.localized_description()))
}

/// The longest side of a texture on every GPU of a Mac.
const MAX_SIDE: usize = 16384;

/// An `InvalidInput` error for a size that no texture has.
fn check_size(width: usize, height: usize) -> io::Result<()> {
    if width.max(height) <= MAX_SIDE {
        return Ok(());
    }
    let text = format!("a picture of {width} by {height} pixels is larger than {MAX_SIDE} on a side");
    Err(io::Error::new(io::ErrorKind::InvalidInput, text))
}

/// The error for a draw that Metal has no texture or commands for.
fn refused() -> io::Error {
    io::Error::other("Metal gave no texture or command buffer")
}

/// What a pipeline of the vertex shader `vs` begins with, whose pixels are laid over what is there.
fn laid_over(vs: &MTLFunction) -> Retained<MTLRenderPipelineDescriptor> {
    let desc = MTLRenderPipelineDescriptor::new();
    desc.set_vertex_function(Some(vs));
    let attachment = desc.color_attachments().at(0);
    attachment.set_pixel_format(MTLPixelFormat::BGRA8Unorm);
    attachment.set_blending(true);
    attachment.set_source_rgb_factor(MTLBlendFactor::One);
    attachment.set_source_alpha_factor(MTLBlendFactor::One);
    attachment.set_destination_rgb_factor(MTLBlendFactor::OneMinusSourceAlpha);
    attachment.set_destination_alpha_factor(MTLBlendFactor::OneMinusSourceAlpha);
    desc
}

/// The pipeline of a box that `shader` fills, with the vertex shader of `library`.
fn fill(
    device: &MTLDevice,
    library: &MTLLibrary,
    shader: &Shader,
    has_depth: bool,
) -> io::Result<Retained<MTLRenderPipelineState>> {
    let missing = |name: &str| io::Error::other(format!("no shader function {name}"));
    let place = library.function(&NSString::from_text("vs_fill")).ok_or_else(|| missing("vs_fill"))?;
    let own = device
        .compile(&NSString::from_text(shader.metal))
        .map_err(|error| metal_error("it does not compile", &error))?;
    let paint = own.function(&NSString::from_text("fill")).ok_or_else(|| missing("fill"))?;
    let desc = laid_over(&place);
    desc.set_fragment_function(Some(&paint));
    desc.set_depth_format(if has_depth { MTLPixelFormat::Depth16Unorm } else { MTLPixelFormat::Invalid });
    device.pipeline(&desc).map_err(|error| metal_error("no render pipeline", &error))
}

impl Renderer {
    /// A renderer on the system's Metal device. An error when the Mac has no
    /// device, command queue, shader, pipeline or atlas texture.
    pub fn new() -> io::Result<Renderer> {
        let device = MTLDevice::system_default().ok_or_else(|| io::Error::other("no Metal device"))?;
        let queue = device.new_command_queue().ok_or_else(|| io::Error::other("no Metal command queue"))?;
        let source = NSString::from_text(include_str!("shader.metal"));
        let library = device.compile(&source).map_err(|error| metal_error("the shader does not compile", &error))?;
        let vs =
            library.function(&NSString::from_text("vs")).ok_or_else(|| io::Error::other("no shader function vs"))?;
        let desc = laid_over(&vs);
        let mut pipelines = [Vec::new(), Vec::new()];
        for kinds in PIPELINE_KINDS {
            let constants = MTLFunctionConstantValues::new();
            // SAFETY: `kinds` is a `u32`, which is the shader's `uint`.
            unsafe { constants.set_value((&raw const kinds).cast(), MTLDataType::UInt, 0) };
            let fs = library
                .specialized(&NSString::from_text("fs"), &constants)
                .map_err(|error| metal_error("no fragment shader", &error))?;
            desc.set_fragment_function(Some(&fs));
            for (set, format) in pipelines.iter_mut().zip([MTLPixelFormat::Invalid, MTLPixelFormat::Depth16Unorm]) {
                desc.set_depth_format(format);
                let pipeline = device.pipeline(&desc).map_err(|error| metal_error("no render pipeline", &error))?;
                set.push(pipeline);
            }
        }
        let function = |name: &str| {
            library
                .function(&NSString::from_text(name))
                .ok_or_else(|| io::Error::other(format!("no shader function {name}")))
        };
        desc.set_vertex_function(Some(&*function("vs_solid")?));
        desc.set_fragment_function(Some(&*function("fs_solid")?));
        desc.set_depth_format(MTLPixelFormat::Depth16Unorm);
        desc.color_attachments().at(0).set_blending(false);
        let solid_pipeline = device.pipeline(&desc).map_err(|error| metal_error("no solid pipeline", &error))?;
        let depth_state = |compare: MTLCompareFunction, write: bool| {
            let desc = MTLDepthStencilDescriptor::new();
            desc.set_compare(compare);
            desc.set_write(write);
            device.new_depth_state(&desc).ok_or_else(|| io::Error::other("no depth state"))
        };
        let depth_write = depth_state(MTLCompareFunction::Greater, true)?;
        let depth_test = depth_state(MTLCompareFunction::Greater, false)?;
        let atlas = Atlas::shared(&device, Kind::Mask);
        if !atlas.borrow_mut().make() {
            return Err(io::Error::other("no mask atlas texture"));
        }
        let colour = Atlas::shared(&device, Kind::Colour);
        let semaphore = Semaphore::new(FRAMES_IN_FLIGHT as u8);
        let signalled = semaphore.clone();
        let done = Block::new(move |_: *const Object| signalled.signal());
        Ok(Renderer {
            device,
            queue,
            pipelines,
            fills: Vec::new(),
            solid_pipeline,
            depth_write,
            depth_test,
            depth: None,
            atlas,
            colour,
            images: FastMap::default(),
            layers: Vec::new(),
            calls: Vec::new(),
            blurs: Vec::new(),
            blurred: Blurs::default(),
            library,
            ranges: Vec::new(),
            pass: MTLRenderPassDescriptor::new(),
            semaphore,
            done,
            frame: 0,
            clear: [1., 1., 1., 1.],
            see_through: false,
            offscreen: None,
            #[cfg(test)]
            written_bytes: 0,
            #[cfg(test)]
            shortcuts: Shortcuts { specialize: true, rings: true, solids: true, runs: true },
        })
    }

    /// Whether a draw call runs the smallest pipeline for its kinds: always,
    /// but a test can make every call run the pipeline of every kind.
    fn specialize(&self) -> bool {
        #[cfg(test)]
        return self.shortcuts.specialize;
        #[cfg(not(test))]
        true
    }

    /// Whether borders with no fill are rings: always, but a test can turn it off.
    fn rings(&self) -> bool {
        #[cfg(test)]
        return self.shortcuts.rings;
        #[cfg(not(test))]
        true
    }

    /// Whether the solid pass runs: always, but a test can turn it off.
    fn solids(&self) -> bool {
        #[cfg(test)]
        return self.shortcuts.solids;
        #[cfg(not(test))]
        true
    }

    /// Whether a call is cut into the runs in view: always, but a test can turn it off.
    fn runs(&self) -> bool {
        #[cfg(test)]
        return self.shortcuts.runs;
        #[cfg(not(test))]
        true
    }

    /// Makes the pipelines of the shaders that `draws` fill a box with, for a pass with a depth target or without. A
    /// shader that Metal does not take is said once, and the background of its element shows.
    fn make_fills(&mut self, draws: &[Draw], has_depth: bool) {
        for shader in draws.iter().filter_map(|draw| draw.shader) {
            if self.fills.iter().any(|fill| (fill.shader, fill.has_depth) == (shader, has_depth)) {
                continue;
            }
            let made = (!shader.metal.is_empty()).then(|| fill(&self.device, &self.library, shader, has_depth));
            let pipeline = made.and_then(|made| {
                made.inspect_err(|error| eprintln!("organza: the shader {} is not drawn: {error}", shader.name)).ok()
            });
            self.fills.push(Fill { shader, has_depth, pipeline });
        }
    }

    /// The depth target for a target of `width` by `height` pixels: the kept
    /// one, or a new one when the size changed. In tile memory only on a GPU
    /// that has it, as Apple's GPUs do.
    fn depth_target(&mut self, width: usize, height: usize) -> Option<Retained<MTLTexture>> {
        if let Some(depth) = &self.depth
            && (depth.width(), depth.height()) == (width, height)
        {
            return Some(depth.clone());
        }
        let desc = MTLTextureDescriptor::flat(MTLPixelFormat::Depth16Unorm, width, height, false);
        desc.set_usage(MTLTextureUsage::RenderTarget);
        let tiled = self.device.supports_family(MTLGPUFamily::Apple1);
        desc.set_storage_mode(if tiled { MTLStorageMode::Memoryless } else { MTLStorageMode::Private });
        self.depth = self.device.new_texture(&desc);
        self.depth.clone()
    }

    /// Sets the colour that each frame is cleared to before it is drawn.
    pub fn set_clear(&mut self, colour: Color) {
        self.clear = [colour.r as f64, colour.g as f64, colour.b as f64, colour.a as f64];
    }

    /// Leaves the pixels that the page does not cover clear, so that what is
    /// behind the window's layer shows there.
    #[cfg(target_os = "macos")]
    pub(crate) fn set_see_through(&mut self, see_through: bool) {
        self.see_through = see_through;
    }

    /// Gives GPU memory back that a window at rest does not need: the targets
    /// and the buffers of every layer, and for [`Trim::Hidden`] the images too.
    /// The screen keeps the last frame, and the next one copies the instances
    /// it draws from the `Ui` again. Call it with [`Ui::trim_memory`].
    /// A command buffer keeps what it reads, so
    /// frames in flight still finish.
    pub fn trim(&mut self, how: Trim) {
        self.offscreen = None;
        self.depth = None;
        self.blurred.clear();
        self.layers = Vec::new();
        (self.calls, self.ranges) = (Vec::new(), Vec::new());
        if how == Trim::Hidden {
            self.images = FastMap::default();
        }
    }

    /// The Metal device this renderer draws with, for a layer that the app makes itself.
    pub fn device(&self) -> &MTLDevice {
        &self.device
    }

    /// The buffer that holds `layer` as it is in `ui`, for frame `frame`. The
    /// instances are written only when their version is new, and then into a
    /// buffer that no frame in flight reads. The buffer gets only the ranges
    /// that changed since the version it holds; a new buffer gets all.
    fn upload(&mut self, ui: &Ui, layer: u32, frame: usize) -> Option<Uploaded> {
        let (instances, version) = ui.layer_instances(layer);
        if self.layers.len() <= layer as usize {
            self.layers.resize_with(layer as usize + 1, Default::default);
        }
        let gpu = &mut self.layers[layer as usize];
        if let Some(entry) = gpu.buffers.iter_mut().find(|b| b.version == version) {
            entry.last_frame = Some(frame);
            return Some(entry.uploaded());
        }
        let bytes = std::mem::size_of_val(instances).max(64);
        // A buffer much bigger than the instances is not reused: a layer that became small gets a small one.
        let free = gpu
            .buffers
            .iter()
            .position(|b| !in_flight(b.last_frame, frame) && b.capacity >= bytes && b.capacity <= 4 * bytes);
        let index = match free {
            Some(index) => index,
            None => {
                let capacity = buffer_room(bytes);
                let buffer = self.device.new_buffer(capacity, MTLResourceOptions::StorageModeShared)?;
                gpu.buffers.push(GpuBuffer {
                    buffer,
                    capacity,
                    version: 0,
                    blocks: Rc::default(),
                    rings: Rc::default(),
                    last_frame: None,
                });
                gpu.buffers.len() - 1
            }
        };
        let entry = &mut gpu.buffers[index];
        // A new buffer has version 0, which has no answer: every instance is copied.
        let ranges = &mut self.ranges;
        if !ui.layer_changes_into(layer, entry.version, ranges) {
            entry.rings = Rc::default();
            ranges.push(0..instances.len() as u32);
        }
        write_ranges(&entry.buffer, instances, ranges);
        note(instances, ranges, Rc::make_mut(&mut entry.blocks), Rc::make_mut(&mut entry.rings));
        #[cfg(test)]
        {
            self.written_bytes +=
                ranges.iter().map(|r| (r.end - r.start) as usize * std::mem::size_of::<Instance>()).sum::<usize>();
        }
        entry.version = version;
        entry.last_frame = Some(frame);
        Some(entry.uploaded())
    }

    /// Drops the buffers no frame in flight reads and that are not needed:
    /// all of a layer that was removed, and a layer's buffers other than its
    /// current one once they have been idle for a while.
    fn release(&mut self, ui: &Ui, frame: usize) {
        self.layers.resize_with(ui.layer_slots(), Default::default);
        for (slot, gpu) in self.layers.iter_mut().enumerate() {
            let live = ui.layer_live(slot as u32);
            let version = ui.layer_instances(slot as u32).1;
            gpu.buffers.retain(|b| {
                in_flight(b.last_frame, frame) || (live && (b.version == version || recent(b.last_frame, frame)))
            });
        }
    }

    /// The texture of an image, made and filled the first time it is drawn.
    fn image_texture(&mut self, ui: &Ui, id: ImageId) -> Option<Retained<MTLTexture>> {
        if let Some(texture) = self.images.get(&id) {
            return Some(texture.clone());
        }
        let image = ui.image(id)?;
        let (width, height) = (image.width as usize, image.height as usize);
        if width == 0 || height == 0 {
            return None;
        }
        let texture = atlas::texture(&self.device, MTLPixelFormat::RGBA8Unorm, width, height)?;
        atlas::write_region(&texture, 0, 0, width, height, &image.pixels);
        self.images.insert(id, texture.clone());
        Some(texture)
    }

    /// Draws the plan `ui.prepare()` returned into the layer's next drawable.
    pub fn draw(&mut self, ui: &Ui, layer: &CAMetalLayer) {
        self.draw_into(ui, || layer.next_drawable());
    }

    /// Draws the plan into the drawable that `next` gives, and shows it.
    pub(crate) fn draw_into(&mut self, ui: &Ui, next: impl FnOnce() -> Option<Retained<CAMetalDrawable>>) {
        self.semaphore.wait();
        let Some(drawable) = next() else {
            self.semaphore.signal();
            return;
        };
        let Some(commands) = self.encode(ui, &drawable.texture()) else {
            self.semaphore.signal();
            return;
        };
        commands.on_completed(&self.done);
        commands.present(&drawable);
        commands.commit();
    }

    /// Draws the plan into a new offscreen texture of `width` by `height`
    /// pixels and returns its bytes: BGRA, `width * 4` bytes per row. A size
    /// that no texture has is an `InvalidInput` error.
    pub fn capture(&mut self, ui: &Ui, width: usize, height: usize) -> io::Result<Vec<u8>> {
        if width == 0 || height == 0 {
            return Ok(Vec::new());
        }
        check_size(width, height)?;
        let desc = MTLTextureDescriptor::flat(MTLPixelFormat::BGRA8Unorm, width, height, false);
        desc.set_usage(MTLTextureUsage::RenderTarget);
        desc.set_storage_mode(MTLStorageMode::Shared);
        let target = self.device.new_texture(&desc).ok_or_else(refused)?;
        self.semaphore.wait();
        let commands = self.encode(ui, &target);
        if let Some(commands) = &commands {
            commands.commit();
            commands.wait_until_completed();
        }
        self.semaphore.signal();
        commands.ok_or_else(refused)?;
        Ok(atlas::read(&target, [0, 0, width, height], 4))
    }

    /// Draws the plan into a kept texture of `width` by `height` pixels, that
    /// only the GPU reads, waits until the GPU is done and returns the GPU's
    /// time for the frame in seconds, from its start to its end. A benchmark
    /// of the GPU's share of a frame reads this. An error for a size that no
    /// texture has, and when Metal gives no texture, buffer or encoder.
    pub fn draw_offscreen(&mut self, ui: &Ui, width: usize, height: usize) -> io::Result<f64> {
        if width == 0 || height == 0 {
            return Ok(0.);
        }
        check_size(width, height)?;
        if self.offscreen.as_ref().is_none_or(|t| (t.width(), t.height()) != (width, height)) {
            let desc = MTLTextureDescriptor::flat(MTLPixelFormat::BGRA8Unorm, width, height, false);
            desc.set_usage(MTLTextureUsage::RenderTarget);
            desc.set_storage_mode(MTLStorageMode::Private);
            self.offscreen = Some(self.device.new_texture(&desc).ok_or_else(refused)?);
        }
        let target = self.offscreen.clone().ok_or_else(refused)?;
        self.semaphore.wait();
        let commands = self.encode(ui, &target);
        if let Some(commands) = &commands {
            commands.commit();
            commands.wait_until_completed();
        }
        self.semaphore.signal();
        commands.map(|c| c.gpu_end() - c.gpu_start()).ok_or_else(refused)
    }

    /// Records the plan into a command buffer that draws into `target`, and
    /// returns it uncommitted. `None` when Metal gives no buffer, encoder or
    /// depth target.
    fn encode(&mut self, ui: &Ui, target: &MTLTexture) -> Option<Retained<MTLCommandBuffer>> {
        let mut draws = std::mem::take(&mut self.calls);
        let commands = self.record(ui, target, &mut draws);
        // The memory stays for the next frame, whether this one came to anything or not.
        draws.clear();
        self.calls = draws;
        commands
    }

    /// [`Renderer::encode`], with `draws` as the empty memory for the draw calls.
    fn record(&mut self, ui: &Ui, target: &MTLTexture, draws: &mut Vec<Draw>) -> Option<Retained<MTLCommandBuffer>> {
        let frame = self.frame;
        self.frame += 1;
        self.release(ui, frame);
        let (tw, th) = (target.width(), target.height());
        // Textures of images that were removed are no longer drawn: drop them.
        self.images.retain(|id, _| ui.image(*id).is_some());
        // A page's background usually covers the whole target first: the clear
        // takes its colour, and the quad is not drawn, so no pixel is shaded twice.
        let backdrop = ui.backdrop(tw, th);
        let least = blur::sizes(ui.plan(), ui.scale(), (tw, th));
        self.blurred.fit(&self.device, &self.library, least, (tw, th)).ok()?;
        self.draws(ui, frame, (tw, th), backdrop.is_some(), draws);
        let solids = draws.iter().any(|d| d.solid);
        let depth = if solids { Some(self.depth_target(tw, th)?) } else { None };
        self.make_fills(draws, solids);
        let commands = self.queue.command_buffer()?;
        let below = match backdrop {
            Some(c) => {
                let channel = |shift: u32| f64::from((c >> shift) & 0xff) / 255.;
                [channel(0), channel(8), channel(16), 1.]
            }
            None if self.see_through => [0.; 4],
            None => self.clear,
        };
        let drawn = self.blurred.page().map_or(target, |page| page);
        let mut encoder = self.begin(&commands, drawn, Some(below), depth.as_deref())?;

        // SAFETY: the shaders read the instances of the call at 0, which are in the buffer, and the
        // uniforms at 1, which are as the shader has them. `draws` cut the rectangle to the target.
        let set = |encoder: &MTLRenderCommandEncoder, draw: &Draw| unsafe {
            encoder.set_vertex_buffer(Some(&draw.buffer), draw.offset, 0);
            encoder.set_vertex_bytes((&raw const draw.uniforms).cast(), size_of::<Uniforms>(), 1);
            encoder.set_scissor(draw.scissor);
        };
        // SAFETY: `set` ran for this call, and the textures are set.
        let strip = |encoder: &MTLRenderCommandEncoder, draw: &Draw| unsafe {
            encoder.draw(MTLPrimitiveType::TriangleStrip, 0, 4, draw.len);
        };
        if solids {
            encoder.set_pipeline(&self.solid_pipeline);
            encoder.set_depth_state(Some(&self.depth_write));
            for draw in draws.iter().filter(|d| d.solid) {
                set(&encoder, draw);
                strip(&encoder, draw);
            }
            encoder.set_depth_state(Some(&self.depth_test));
        }
        let pipelines = &self.pipelines[usize::from(solids)];
        let mut pipeline = None;
        let mut blurs = self.blurs.iter().peekable();
        for (index, draw) in draws.iter().enumerate() {
            while let Some((_, blur)) = blurs.next_if(|(before, _)| *before == index) {
                encoder.end();
                self.blurred.run(&commands, blur)?;
                encoder = self.begin(&commands, drawn, None, None)?;
                pipeline = None;
            }
            if let Some(shader) = draw.shader {
                let mut fills = self.fills.iter().filter(|fill| (fill.shader, fill.has_depth) == (shader, solids));
                let Some(fill) = fills.next().and_then(|fill| fill.pipeline.as_ref()) else { continue };
                encoder.set_pipeline(fill);
                pipeline = None;
            } else {
                let wanted = if self.specialize() { pipeline_for(draw.kinds) } else { PIPELINE_KINDS.len() - 1 };
                if pipeline != Some(wanted) {
                    encoder.set_pipeline(&pipelines[wanted]);
                    pipeline = Some(wanted);
                }
            }
            if let Some(texture) = &draw.image {
                // SAFETY: the shader reads a flat texture at 1.
                unsafe { encoder.set_fragment_texture(Some(texture), 1) };
            }
            set(&encoder, draw);
            // SAFETY: the uniforms are as the shader has them.
            unsafe { encoder.set_fragment_bytes((&raw const draw.uniforms).cast(), size_of::<Uniforms>(), 1) };
            strip(&encoder, draw);
        }
        encoder.end();
        if self.blurred.page().is_some() {
            self.blurred.show(&commands, target)?;
        }
        Some(commands)
    }

    /// Starts a pass that draws into `target`, after a clear to `below` or over what it holds, with the textures of
    /// the atlases set. `None` when Metal gives no encoder.
    fn begin(
        &self,
        commands: &MTLCommandBuffer,
        target: &MTLTexture,
        below: Option<[f64; 4]>,
        depth: Option<&MTLTexture>,
    ) -> Option<Retained<MTLRenderCommandEncoder>> {
        // The kept pass gets its targets only here, and nothing returns before they are taken away.
        let color = self.pass.color_attachments().at(0);
        color.set_texture(Some(target));
        color.set_load_action(if below.is_some() { MTLLoadAction::Clear } else { MTLLoadAction::Load });
        color.set_store_action(MTLStoreAction::Store);
        let [red, green, blue, alpha] = below.unwrap_or_default();
        color.set_clear_color(MTLClearColor { red, green, blue, alpha });
        let attachment = self.pass.depth_attachment();
        if let Some(depth) = depth {
            attachment.set_texture(Some(depth));
            attachment.set_load_action(MTLLoadAction::Clear);
            attachment.set_store_action(MTLStoreAction::DontCare);
            attachment.set_clear_depth(CLEAR_DEPTH);
        }

        let encoder = commands.render_encoder(&self.pass);
        // The encoder has read the targets. The drawable's texture is the layer's to reuse.
        color.set_texture(None);
        attachment.set_texture(None);
        let encoder = encoder?;
        let mask = self.atlas.borrow().texture().cloned();
        if let Some(mask) = &mask {
            // SAFETY: the shader reads flat textures at 0, 1 and 2.
            unsafe {
                encoder.set_fragment_texture(Some(mask), 0);
                encoder.set_fragment_texture(Some(mask), 1);
            }
        }
        if let Some(colour) = &self.colour.borrow().texture().cloned() {
            // SAFETY: as above.
            unsafe { encoder.set_fragment_texture(Some(colour), 2) };
        }
        Some(encoder)
    }

    /// Adds to `draws` the calls of the plan for a target of `size` pixels: their
    /// layers uploaded, their images made, and those that draw nothing left
    /// out. The blurs between them go into `self.blurs`. With `backdrop` the
    /// first call skips its first instance, which the clear draws.
    fn draws(&mut self, ui: &Ui, frame: usize, (tw, th): (usize, usize), backdrop: bool, draws: &mut Vec<Draw>) {
        let scale = ui.scale();
        let (mask_size, colour_size) = (self.atlas.borrow().size() as f32, self.colour.borrow().size() as f32);
        let stride = std::mem::size_of::<Instance>();
        let mut bound: Option<(u32, Uploaded)> = None;
        // The depth numbers given so far. No two calls share one, so the test never compares equal depths,
        // which a GPU may tell apart when it compares before it rounds to 16 bits.
        let mut numbered = 0;
        self.blurs.clear();
        // The solid pass would draw what lies over a blur before it.
        let has_blur = blur::any(ui.plan());
        let mut blurred = None;
        for (index, item) in ui.plan().iter().enumerate() {
            let x0 = (item.clip.x * scale).floor().max(0.) as usize;
            let y0 = (item.clip.y * scale).floor().max(0.) as usize;
            let x1 = ((item.clip.x + item.clip.w) * scale).ceil().max(0.) as usize;
            let y1 = ((item.clip.y + item.clip.h) * scale).ceil().max(0.) as usize;
            let (x0, y0, x1, y1) = (x0.min(tw), y0.min(th), x1.min(tw), y1.min(th));
            if x1 <= x0 || y1 <= y0 {
                continue;
            }
            if let Some(blur) = Blur::of(item, scale, (tw, th)) {
                blurred = self.blurred.picture(&blur).cloned().map(|picture| (picture, blur.place()));
                if blurred.is_some() {
                    self.blurs.push((draws.len(), blur));
                }
                continue;
            }
            // The call that draws the picture comes after its blur.
            let blur = blurred.as_ref().filter(|_| item.blur.is_some());
            if item.blur.is_some() && blur.is_none() {
                continue;
            }
            let uploaded = match &bound {
                Some((layer, uploaded)) if *layer == item.layer => uploaded.clone(),
                _ => {
                    let Some(uploaded) = self.upload(ui, item.layer, frame) else { continue };
                    bound = Some((item.layer, uploaded.clone()));
                    uploaded
                }
            };
            let count = ui.layer_instances(item.layer).0.len() as u32;
            let Some((mut start, mut len)) = clamp_range(item.start, item.len, count) else { continue };
            if index == 0 && backdrop {
                start += 1;
                len -= 1;
                if len == 0 {
                    continue;
                }
            }
            let image = match item.image {
                Some(id) => match self.image_texture(ui, id) {
                    Some(texture) => Some(texture),
                    None => continue,
                },
                None => blur.map(|(picture, _)| picture.clone()),
            };
            // The picture of a blur says where it lies, in place of how large the atlases are.
            let [across, down, per] = blur.map_or([mask_size, mask_size, colour_size], |(_, place)| *place);
            // The middle of a turned border does not lie along the pixels: no scissor cuts it out.
            let rings: &[u32] = if self.rings() && !item.is_turned() { &uploaded.rings } else { &[] };
            let whole = [x0, y0, x1, y1];
            let cut = self.runs();
            let view = if cut && !item.is_turned() {
                View::new(whole, scale, [item.offset.x, item.offset.y], item.zoom)
            } else {
                View::ALL
            };
            // A faded call has no opaque box, and the middle of a turned box is not cut along the pixels.
            let solids = self.solids() && !has_blur && item.opacity == 1. && !item.is_turned();
            let turned = if item.is_turned() { TURNED } else { 0 };
            let Mapped { place: [left, top, zoom], turn, warp } = mapped(item);
            let mut push = |start: u32, len: u32, kinds: u32, sides: [[usize; 4]; 4]| {
                let solid = solids && kinds & SOLID != 0 && numbered + (len as usize) < DEPTH_NUMBERS;
                let number = numbered as f32;
                numbered = (numbered + if solid { len as usize } else { 1 }).min(DEPTH_NUMBERS - 1);
                for [x0, y0, x1, y1] in sides {
                    if x1 <= x0 || y1 <= y0 {
                        continue;
                    }
                    draws.push(Draw {
                        buffer: uploaded.buffer.clone(),
                        offset: start as usize * stride,
                        len: len as usize,
                        kinds: kinds | turned,
                        solid,
                        scissor: MTLScissorRect { x: x0, y: y0, width: x1 - x0, height: y1 - y0 },
                        uniforms: Uniforms {
                            a: [tw as f32, th as f32, left, top],
                            b: [scale, across, down, zoom],
                            c: [per, colour_size, item.opacity, number],
                            cut: item.cut.map_or(organza::scene::NO_CLIP, |c| [c.x, c.y, c.right(), c.bottom()]),
                            turn: [turn[0], turn[1], f32::from(u8::from(item.is_turned())), f32::from(u8::from(solid))],
                            warp,
                            across: [turn[2], turn[3], 0., 0.],
                        },
                        image: image.clone(),
                        shader: item.shader,
                    });
                }
            };
            if item.shader.is_some() {
                // The call reads the two halves of the box as one instance.
                let halves = &ui.layer_instances(item.layer).0[start as usize..][..len as usize];
                if halves.len() == 2 && !view.hides(blocks::bounds(&halves[0])) {
                    push(start, 1, 0, [whole, [0; 4], [0; 4], [0; 4]]);
                }
                continue;
            }
            for (start, len, ring) in parts(start, len, rings) {
                if ring {
                    let instance = &ui.layer_instances(item.layer).0[start as usize];
                    if !view.hides(blocks::bounds(instance)) {
                        let sides = around(whole, middle(instance, item.offset.x, item.offset.y, item.zoom, scale));
                        push(start, len, bit(KIND_QUAD), sides);
                    }
                    continue;
                }
                let pipeline = |kinds: u32| if cut { pipeline_for(kinds | turned) } else { 0 };
                for (from, len, kinds) in blocks::runs(&uploaded.blocks, (start, start + len), view, pipeline) {
                    push(from, len, kinds, [whole, [0; 4], [0; 4], [0; 4]]);
                }
            }
        }
    }
}

/// A draw call's range of instances, cut to the `count` the layer holds.
/// `None` when no instance is left to draw.
fn clamp_range(start: u32, len: u32, count: u32) -> Option<(u32, u32)> {
    let len = len.min(count.saturating_sub(start));
    (len > 0).then_some((start, len))
}

#[cfg(kani)]
mod proofs {
    use super::*;

    /// FFI-07: for any `start`, `len` and `count`, a range `clamp_range` returns is non-empty and
    /// inside `count`, starts where it was asked to, and is the largest such: no instance that
    /// the draw call asked for and the layer holds is cut off. `None` only when nothing is left.
    #[kani::proof]
    fn clamp_range_stays_inside_the_layer() {
        let (start, len, count): (u32, u32, u32) = (kani::any(), kani::any(), kani::any());
        match clamp_range(start, len, count) {
            Some((s, n)) => {
                assert!(s == start && n > 0 && n <= len);
                assert!(u64::from(s) + u64::from(n) <= u64::from(count));
                assert!(n == len || u64::from(s) + u64::from(n) == u64::from(count));
            }
            None => assert!(len == 0 || start >= count),
        }
    }
}

#[cfg(test)]
mod fill_tests;

#[cfg(test)]
mod tests {
    use organza::scene::{KIND_IMAGE, KIND_SHADOW};
    use organza::text::FakeText;
    use organza::{El, Shadow, Slot, Ui, canvas, div, img, point, rgb, size, text};

    use super::*;
    use crate::sys::foundation::NSObject;
    use crate::sys::metal::MTLRenderPassAttachmentDescriptor;
    use crate::sys::{messages, subclass};

    /// A UI whose root holds one cached layer of `quads` red quads, and the
    /// slots of the quads and of the layer. The UI is prepared once.
    fn layered(quads: usize) -> (Ui, Vec<Slot>, Slot) {
        let quad_slots: Vec<Slot> = (0..quads).map(|_| Slot::default()).collect();
        let layer_slot = Slot::default();
        let mut layer = div().layer().slot(&layer_slot);
        for slot in &quad_slots {
            layer = layer.child(div().h(2.).bg(rgb(0xff0000)).slot(slot));
        }
        let root = div().size_full().child(layer);
        let mut ui = Ui::new(Box::new(FakeText::default()), size(100., 100.), 1., root);
        ui.prepare();
        (ui, quad_slots, layer_slot)
    }

    /// The layer the quads are in: the first live layer that is not the root.
    fn cached_layer(ui: &Ui) -> usize {
        (1..ui.layer_slots() as u32).find(|&l| ui.layer_live(l)).expect("a cached layer") as usize
    }

    /// Prepares and draws `frames` frames, each one after the last.
    fn run(renderer: &mut Renderer, ui: &mut Ui, frames: usize) {
        for _ in 0..frames {
            ui.prepare();
            renderer.capture(ui, 100, 100).unwrap();
        }
    }

    subclass! {
        /// A command queue that never has a buffer.
        struct OrganzaEmptyQueue: NSObject, state: (), protocols: [];
        const QUEUE_METHODS;

        own "commandBuffer" fn command_buffer(&self) -> Option<Retained<Object>> {
            None
        }
    }

    messages! {
        const QUEUE_SENT;

        impl OrganzaEmptyQueue {
            super_init with_state() -> Retained<OrganzaEmptyQueue> = "init";
        }

        impl MTLRenderPassAttachmentDescriptor {
            /// The target that the pass holds.
            call texture() -> Option<Retained<MTLTexture>> = "texture";
        }
    }

    #[test]
    fn a_frame_that_metal_gives_no_buffer_for_leaves_no_target_and_keeps_the_memory() {
        let mut renderer = Renderer::new().unwrap();
        // The second box is not the backdrop, so the frame has a solid pass and a depth target.
        let root = div().size_full().bg(rgb(0x202020)).child(div().w(300.).h(300.).bg(rgb(0xff0000)));
        let mut ui = Ui::new(Box::new(FakeText::default()), size(400., 400.), 1., root);
        ui.prepare();
        let held = |renderer: &Renderer| {
            let color = renderer.pass.color_attachments().at(0).texture().is_some();
            (color, renderer.pass.depth_attachment().texture().is_some())
        };
        assert!(renderer.draw_offscreen(&ui, 400, 400).is_ok());
        assert!(renderer.depth.is_some(), "the frame has both targets");
        assert_eq!(held(&renderer), (false, false));
        let memory = renderer.calls.capacity();
        assert!(memory > 0);

        // SAFETY: the renderer only asks its queue for a buffer, and this answers that.
        let empty = unsafe { OrganzaEmptyQueue::with_state(()).cast() };
        let queue = std::mem::replace(&mut renderer.queue, empty);
        assert!(renderer.draw_offscreen(&ui, 400, 400).is_err());
        assert_eq!(held(&renderer), (false, false), "a target of the lost frame is still held");
        assert_eq!(renderer.calls.capacity(), memory, "the memory of the draw calls is lost");
        assert!(renderer.calls.is_empty());

        renderer.queue = queue;
        assert!(renderer.draw_offscreen(&ui, 400, 400).is_ok(), "the next frame is drawn");
        assert_eq!((QUEUE_METHODS.len(), QUEUE_SENT.len()), (1, 2));
    }

    #[test]
    fn a_frame_in_flight_is_the_only_reader_a_buffer_has_to_wait_for() {
        assert!(!in_flight(None, 5));
        assert!(in_flight(Some(4), 5));
        assert!(in_flight(Some(3), 5));
        assert!(!in_flight(Some(2), 5), "three frames back is done");
    }

    #[test]
    fn a_layer_that_does_not_change_holds_one_buffer() {
        let mut renderer = Renderer::new().unwrap();
        let (mut ui, _, _) = layered(3);
        run(&mut renderer, &mut ui, 8);
        let layer = cached_layer(&ui);
        assert_eq!(renderer.layers[layer].buffers.len(), 1);
    }

    #[test]
    fn a_layer_that_changes_every_frame_holds_no_more_than_the_frames_in_flight() {
        let mut renderer = Renderer::new().unwrap();
        let (mut ui, quads, _) = layered(3);
        for step in 0..12u32 {
            ui.set_bg(quads[0].get().unwrap(), rgb(step * 0x0a0a0a));
            run(&mut renderer, &mut ui, 1);
        }
        let layer = cached_layer(&ui);
        assert!(
            renderer.layers[layer].buffers.len() <= FRAMES_IN_FLIGHT,
            "{} buffers",
            renderer.layers[layer].buffers.len()
        );
    }

    #[test]
    fn a_window_at_rest_holds_no_layer_buffer_and_the_next_frame_is_the_same() {
        let mut renderer = Renderer::new().unwrap();
        let (mut ui, quads, _) = layered(4000);
        run(&mut renderer, &mut ui, 2);
        ui.trim_memory(Trim::Idle);
        renderer.trim(Trim::Idle);
        assert!(renderer.layers.is_empty());
        ui.set_bg(quads[1].get().unwrap(), rgb(0x00ff00));
        ui.prepare();
        let after = renderer.capture(&ui, 100, 100).unwrap();
        let new = Renderer::new().unwrap().capture(&ui, 100, 100).unwrap();
        assert!(after == new, "a change after the rest is drawn");
    }

    #[test]
    fn a_removed_layer_releases_its_buffers() {
        let mut renderer = Renderer::new().unwrap();
        let (mut ui, _, layer_slot) = layered(3);
        run(&mut renderer, &mut ui, 2);
        let layer = cached_layer(&ui);
        assert!(!renderer.layers[layer].buffers.is_empty());
        ui.remove(layer_slot.get().unwrap());
        run(&mut renderer, &mut ui, FRAMES_IN_FLIGHT + 1);
        assert!(!ui.layer_live(layer as u32));
        assert!(renderer.layers[layer].buffers.is_empty());
    }

    #[test]
    fn a_layer_that_became_much_smaller_gets_a_smaller_buffer() {
        let mut renderer = Renderer::new().unwrap();
        let (mut ui, quads, _) = layered(40);
        run(&mut renderer, &mut ui, 2);
        for slot in &quads[1..] {
            ui.remove(slot.get().unwrap());
        }
        run(&mut renderer, &mut ui, 2 * FRAMES_IN_FLIGHT);
        let layer = cached_layer(&ui);
        let bytes = std::mem::size_of_val(ui.layer_instances(layer as u32).0);
        let buffers = &renderer.layers[layer].buffers;
        assert_eq!(buffers.len(), 1, "the big buffer is released");
        assert_eq!(buffers[0].capacity, bytes.max(64).next_power_of_two());
    }

    #[test]
    fn capture_of_an_empty_size_is_empty() {
        let mut renderer = Renderer::new().unwrap();
        let mut ui = Ui::new(Box::new(FakeText::default()), size(10., 10.), 1., div());
        ui.prepare();
        assert!(renderer.capture(&ui, 0, 10).unwrap().is_empty());
        assert!(renderer.capture(&ui, 10, 0).unwrap().is_empty());
        let error = renderer.capture(&ui, 20_000, 20_000).expect_err("no texture is that large");
        assert_eq!(error.kind(), io::ErrorKind::InvalidInput);
    }

    #[test]
    fn a_draw_range_is_cut_to_the_instances_uploaded() {
        assert_eq!(clamp_range(2, 3, 10), Some((2, 3)));
        assert_eq!(clamp_range(8, 5, 10), Some((8, 2)));
        assert_eq!(clamp_range(10, 5, 10), None);
        assert_eq!(clamp_range(12, 1, 10), None);
        assert_eq!(clamp_range(0, 4, 0), None);
    }

    #[test]
    fn a_new_buffer_gets_every_instance() {
        let mut renderer = Renderer::new().unwrap();
        let (mut ui, _, _) = layered(3);
        run(&mut renderer, &mut ui, 1);
        assert_eq!(renderer.written_bytes, 3 * std::mem::size_of::<Instance>());
    }

    #[test]
    fn a_patch_writes_only_the_bytes_of_its_instance_into_an_older_buffer() {
        let mut renderer = Renderer::new().unwrap();
        let (mut ui, quads, _) = layered(4000);
        let quad = quads[1].get().unwrap();
        for step in 0..=FRAMES_IN_FLIGHT as u32 {
            ui.set_bg(quad, rgb(0x0a0a0a * step));
            run(&mut renderer, &mut ui, 1);
        }
        renderer.written_bytes = 0;
        ui.set_bg(quad, rgb(0x00ff00));
        run(&mut renderer, &mut ui, 1);
        assert_eq!(renderer.written_bytes, std::mem::size_of::<Instance>());
    }

    #[test]
    fn pictures_after_partial_copies_equal_a_new_renderers_picture() {
        let mut renderer = Renderer::new().unwrap();
        let (mut ui, quads, _) = layered(4);
        for step in 0..12u32 {
            ui.set_bg(quads[step as usize % 4].get().unwrap(), rgb(step * 0x111111));
            if step % 3 == 2 {
                continue;
            }
            ui.prepare();
            let partial = renderer.capture(&ui, 100, 100).unwrap();
            let whole = Renderer::new().unwrap().capture(&ui, 100, 100).unwrap();
            assert!(partial == whole, "step {step}");
        }
    }

    /// A page with every kind of instance, in layers that hold different sets
    /// of kinds, so that draw calls run each pipeline: boxes and text; boxes
    /// and shadows; inset shadows; lines, polygons and arcs; gradients, an image and emoji.
    /// Borders with no fill have small and large middles, thin and thick
    /// borders, small and large corners, at whole and fractional places, cut
    /// by a clip, faded, scaled and moved by a fraction, over filled boxes and
    /// under a fill drawn after them.
    fn every_kind_page(image: ImageId, backdrop: u32) -> El {
        let card = |w: f32, h: f32, r: f32, b: f32| {
            div().absolute().w(w).h(h).rounded(r).border(b).border_color(rgb(0x3060c0).opacity(0.8))
        };
        let mut boxes = div().absolute().size_full().layer().child(card(170., 160., 8., 1.).left(30.5).top(40.25));
        for (n, (x, y)) in [(4., 4.), (60.5, 7.25), (10.3, 70.6), (90., 90.), (3.7, 120.1)].into_iter().enumerate() {
            let n = n as f32;
            boxes = boxes
                .child(div().absolute().left(x + 6.).top(y + 4.).w(20.).h(8.).bg(rgb(0xe02020)))
                .child(card(40. + n * 7.5, 30.5 + n, 2. + n * 4., 1. + n * 0.75).left(x).top(y))
                .child(div().absolute().left(x + 2.).top(y + 20.).w(12.).h(4.).bg(rgb(0x20a020)))
                .child(text("Ag 12").absolute().left(x + 3.).top(y + 8.).text_color(rgb(0x202020)));
        }
        let boxes = boxes
            .child(card(5., 5., 1., 2.).left(140.).top(4.))
            .child(card(30., 12., 20., 1.).left(130.).top(130.))
            .child(card(20., 30., 2., 6.).left(150.).top(100.))
            .child(
                div()
                    .absolute()
                    .left(120.)
                    .top(10.)
                    .w(30.)
                    .h(50.)
                    .overflow_hidden()
                    .child(card(60., 70., 6., 2.).left(-10.).top(-5.)),
            )
            .child(div().absolute().left(100.).top(60.).w(50.).h(30.).opacity(0.5).child(card(48., 28., 5., 1.5)))
            .child(div().absolute().left(20.).top(140.).w(60.).h(30.).scale(1.37).child(card(56., 26., 7., 1.)))
            .child(
                div()
                    .absolute()
                    .left(100.)
                    .top(150.)
                    .w(60.)
                    .h(30.)
                    .translate(0.3, 0.6)
                    .child(card(50.5, 20.25, 4., 1.25)),
            );
        let shadows = div()
            .absolute()
            .size_full()
            .layer()
            .child(div().absolute().left(150.5).top(170.).w(40.).h(25.).rounded(6.).bg(rgb(0xffffff)).shadow(
                rgb(0x000000).opacity(0.3),
                point(0., 2.),
                8.,
                0.,
            ))
            .child(card(30., 20., 4., 1.).left(160.).top(172.));
        let insets = div().absolute().size_full().layer().child(
            card(40., 24., 7., 1.5).left(105.).top(172.).bg(rgb(0xe0e0e0)).shadows([
                Shadow::new(rgb(0xffffff), point(0., 1.), 0., 0.).inset(),
                Shadow::new(rgb(0x000000).opacity(0.4), point(1., 2.), 6., 1.).inset(),
                Shadow::new(rgb(0x000000).opacity(0.3), point(0., 1.), 3., 0.),
            ]),
        );
        let shapes = div().absolute().left(5.).top(170.).w(60.).h(40.).layer().child(
            canvas(|c| {
                c.line(point(0., 0.), point(60., 30.), 2.5, rgb(0x8020a0));
                c.triangle(point(5., 35.), point(25., 10.), point(40., 38.), rgb(0x20a080).opacity(0.7));
                c.arc(point(45., 15.), 10., 0.5, 4., 3., rgb(0xc06000));
            })
            .size_full(),
        );
        let pictures = div()
            .absolute()
            .left(70.)
            .top(195.)
            .w(140.)
            .h(24.)
            .layer()
            .child(div().absolute().left(0.).top(0.).w(50.).h(20.).rounded(5.).bg_gradient(
                30.,
                rgb(0xff0000),
                rgb(0x0000ff),
            ))
            .child(img(image).absolute().left(55.5).top(1.).w(30.).h(20.).rounded(4.))
            .child(text("\u{1F600}\u{1F680}").absolute().left(90.).top(0.));
        // Opaque boxes over and under each other, text and borders: large and
        // small, round, with a border, at fractional places, cut by a clip that
        // ends at a fraction, scaled, half faded, and one that is nearly opaque.
        let fill =
            |x: f32, y: f32, w: f32, h: f32, colour: u32| div().absolute().left(x).top(y).w(w).h(h).bg(rgb(colour));
        let solids = div()
            .absolute()
            .size_full()
            .layer()
            .child(fill(8.25, 12.5, 190., 150., 0xe8f0ff).rounded(9.).border(1.5).border_color(rgb(0x8090a0)))
            .child(text("under").absolute().left(40.).top(60.).text_color(rgb(0x000000)))
            .child(fill(30.4, 50.7, 80., 40., 0xffe0c0).rounded(4.))
            .child(fill(60., 70., 30., 30., 0x40a060).opacity(0.5))
            .child(text("over").absolute().left(44.).top(64.).text_color(rgb(0x102030)))
            .child(
                div()
                    .absolute()
                    .left(100.3)
                    .top(30.6)
                    .w(60.4)
                    .h(50.3)
                    .overflow_hidden()
                    .child(fill(-20., -10., 150., 140., 0xc0d0e0).rounded(12.)),
            )
            .child(
                div()
                    .absolute()
                    .left(20.)
                    .top(110.)
                    .w(70.)
                    .h(40.)
                    .scale(1.21)
                    .child(fill(3.3, 2.2, 50., 25., 0xd0c0f0).border(2.).border_color(rgb(0x302060).opacity(0.4))),
            )
            .child(div().absolute().left(120.).top(100.).w(60.).h(40.).bg(rgb(0x202830).opacity(0.99)));
        div()
            .size_full()
            .bg(rgb(backdrop))
            .child(solids)
            .child(boxes)
            .child(shadows)
            .child(insets)
            .child(shapes)
            .child(pictures)
    }

    #[test]
    fn an_inset_line_is_sharp_and_a_blurred_one_fades_inwards() {
        for scale in [0.64f32, 0.875, 1., 1.25, 1.5, 2.] {
            let side = (100. * scale).round() as usize;
            // The red of the column through the middle of a box from 20 to 60.
            let column = |shadow: Shadow| -> Vec<u8> {
                let card = div().absolute().left(20.).top(20.).w(60.).h(40.).bg(rgb(0x404040)).shadows(shadow);
                let page = div().size_full().bg(rgb(0x202020)).child(card);
                let mut ui = Ui::new(Box::new(FakeText::default()), size(100., 100.), scale, page);
                ui.prepare();
                let pixels = Renderer::new().unwrap().capture(&ui, side, side).unwrap();
                let x = (50. * scale).round() as usize;
                (0..side).map(|y| pixels[(y * side + x) * 4 + 2]).collect()
            };
            let (top, bottom) = ((20. * scale).round() as usize, (60. * scale).round() as usize);
            let line = column(Shadow::new(rgb(0xffffff), point(0., 1.), 0., 0.).inset());
            let thick = (scale.floor() as usize).max(1);
            for (y, &red) in line.iter().enumerate() {
                let expect = match y {
                    _ if y < top || y >= bottom => 0x20,
                    _ if y < top + thick => 0xff,
                    _ => 0x40,
                };
                assert_eq!(red, expect, "scale {scale}, row {y} of a box from {top} to {bottom}");
            }
            let soft = column(Shadow::new(rgb(0x000000), point(0., 0.), 12., 0.).inset());
            let half = &soft[top..(top + bottom) / 2];
            assert!(half.windows(2).all(|w| w[0] <= w[1]), "scale {scale}: it fades inwards: {half:?}");
            assert!(half[0] < 0x28 && half[half.len() - 1] >= 0x3e, "scale {scale}: from dark to the fill: {half:?}");
        }
    }

    /// Opaque boxes and borders with no fill, all with a large middle, in calls
    /// that are turned: a turned box with what is in it, and a turned clip whose
    /// content is turned back, so that only its cut lies askew. Boxes that are not
    /// turned lie under and over them.
    fn turned_page(backdrop: u32) -> El {
        let fill =
            |x: f32, y: f32, w: f32, h: f32, colour: u32| div().absolute().left(x).top(y).w(w).h(h).bg(rgb(colour));
        let ring = |x: f32, y: f32, w: f32, h: f32| {
            div().absolute().left(x).top(y).w(w).h(h).rounded(6.).border(2.).border_color(rgb(0xc03040))
        };
        let turned = fill(24.3, 20.6, 170., 160., 0xffe0c0)
            .rounded(9.)
            .border(1.5)
            .border_color(rgb(0x8090a0))
            .rotate(17.)
            .child(text("in it").absolute().left(20.).top(12.).text_color(rgb(0x102030)))
            .child(fill(8.4, 30.2, 150., 125., 0xd0c0f0).opacity(0.5))
            .child(fill(14., 9., 140., 142., 0x40a060).overflow_hidden().child(fill(-9., 60., 150., 150., 0x305080)))
            .child(ring(5., 5., 155., 145.));
        // A quarter turn and back is no turn to the last bit, so only the cut is left.
        let straight = div().absolute().left(30.4).top(40.3).w(150.2).h(140.6).overflow_hidden().rotate(90.).child(
            div()
                .absolute()
                .left(-8.)
                .top(-10.5)
                .w(180.)
                .h(170.)
                .rotate(-90.)
                .child(fill(0., 0., 180., 170., 0xc0d0e0))
                .child(ring(6., 6., 160., 150.)),
        );
        div()
            .size_full()
            .bg(rgb(backdrop))
            .child(fill(6., 8., 200., 190., 0xe8f0ff).border(1.).border_color(rgb(0x506070)))
            .child(turned)
            .child(straight)
            .child(fill(70.2, 90.4, 140., 125., 0x203040).rounded(5.))
            .child(ring(60., 70., 150., 140.))
            .child(text("over").absolute().left(90.).top(110.).text_color(rgb(0xf0f0f0)))
    }

    /// Draws `page`, which gets the id of an image, with each shortcut alone and
    /// with all of them, and checks that no pixel differs from the page drawn
    /// with none. `drawn` sees each renderer that drew with a shortcut.
    fn shortcuts_change_no_pixel(page: impl Fn(ImageId, u32) -> El, drawn: impl Fn(&Ui, &Renderer)) {
        let pixels: Vec<u8> = (0..16 * 16).flat_map(|i: u32| [(i * 16) as u8, (255 - i) as u8, 90, 255]).collect();
        for backdrop in [0xfafafa, 0x101418] {
            for scale in [1., 1.5, 2., 3.] {
                let (w, h) = (220., 225.);
                let (pw, ph) = ((w * scale) as usize, (h * scale) as usize);
                let draw = |shortcuts: Shortcuts| {
                    let mut renderer = Renderer::new().unwrap();
                    renderer.shortcuts = shortcuts;
                    let text = crate::CoreText::new(&renderer);
                    let mut ui = Ui::new(Box::new(text), size(w, h), scale, div().size_full());
                    let image = ui.add_image(organza::Image::new(16, 16, pixels.clone()).unwrap());
                    let root = ui.root();
                    ui.append(root, page(image, backdrop));
                    ui.prepare();
                    let bytes = renderer.capture(&ui, pw, ph).unwrap();
                    (bytes, ui, renderer)
                };
                const NONE: Shortcuts = Shortcuts { specialize: false, rings: false, solids: false, runs: false };
                let (without, ..) = draw(NONE);
                assert_eq!(without.len(), pw * ph * 4);
                for shortcuts in [
                    Shortcuts { specialize: true, ..NONE },
                    Shortcuts { rings: true, ..NONE },
                    Shortcuts { solids: true, ..NONE },
                    Shortcuts { runs: true, ..NONE },
                    Shortcuts { specialize: true, rings: true, solids: true, runs: true },
                ] {
                    let (with, ui, renderer) = draw(shortcuts);
                    drawn(&ui, &renderer);
                    let differ: Vec<_> = with
                        .chunks(4)
                        .zip(without.chunks(4))
                        .enumerate()
                        .filter(|(_, (a, b))| a != b)
                        .map(|(at, (a, b))| (at % pw, at / pw, a.to_vec(), b.to_vec()))
                        .collect();
                    assert!(
                        differ.is_empty(),
                        "{shortcuts:?}, backdrop {backdrop:06x} scale {scale}: {} pixels differ, the first (x, y, \
                         with, without): {:?}",
                        differ.len(),
                        &differ[..differ.len().min(8)]
                    );
                }
            }
        }
    }

    /// Whether an opaque box with a large middle is in the buffer.
    fn solid_block(buffer: &GpuBuffer) -> bool {
        buffer.blocks.iter().any(|b| b.kinds & SOLID != 0)
    }

    #[test]
    fn the_smaller_pipelines_the_rings_and_the_solid_pass_change_no_pixel() {
        shortcuts_change_no_pixel(every_kind_page, |_, renderer| {
            let buffers = || renderer.layers.iter().flat_map(|l| &l.buffers);
            for pipeline in 0..PIPELINE_KINDS.len() {
                assert!(
                    buffers().any(|b| b.blocks.iter().any(|b| pipeline_for(b.kinds) == pipeline)),
                    "no call runs pipeline {pipeline}"
                );
            }
            assert!(buffers().any(|b| !b.rings.is_empty()), "no layer has a large middle with no fill");
            assert!(buffers().any(solid_block), "no layer has a large opaque middle");
        });
    }

    /// Layers much larger than the page, moved, so that most rows are out of view: at a
    /// fraction, scaled, turned and inside a clip of their own. Rows of text and boxes, and
    /// every tenth with a stroke, a polygon and an arc that reach into the rows beside it.
    fn scrolled_page(backdrop: u32) -> El {
        let row = |n: u32| {
            let shapes = canvas(|c| {
                c.line(point(2., -6.), point(50., 17.), 2.5, rgb(0x8020a0));
                c.triangle(point(55., 14.), point(65., -4.), point(75., 15.), rgb(0x20a080).opacity(0.7));
                c.arc(point(90., 5.), 9., 0.5, 4., 3., rgb(0xc06000));
            });
            let fill = if n.is_multiple_of(3) { rgb(0xd0c0f0) } else { rgb(0xe0e8f0).opacity(0.6) };
            let row = div().h(11.3).w(130.).bg(fill).border(0.7).border_color(rgb(0x506070)).child(text(n.to_string()));
            if n % 10 == 5 { row.child(shapes.absolute().left(20.).top(0.).size_full()) } else { row }
        };
        let rows = |count: u32| div().absolute().w(130.).layer().children((0..count).map(row));
        let hole = |x: f32, y: f32, w: f32, h: f32| div().absolute().left(x).top(y).w(w).h(h).overflow_hidden();
        div()
            .size_full()
            .bg(rgb(backdrop))
            .child(hole(3.3, 4.6, 100.2, 90.7).child(rows(200).left(-7.4).top(-1003.7)))
            .child(hole(110., 5., 100., 60.).child(rows(120).left(4.).top(-377.2).scale(0.83)))
            .child(hole(110., 70., 100., 70.).child(rows(60).left(4.).top(-20.).rotate(170.)))
            .child(rows(100).left(6.).top(-1020.5))
            .child(rows(100).left(150.5).top(150.25))
    }

    #[test]
    fn leaving_out_what_is_scrolled_away_changes_no_pixel() {
        shortcuts_change_no_pixel(
            |_, backdrop| scrolled_page(backdrop),
            |ui, renderer| {
                let ends = |item: &organza::scene::DrawItem| (item.start, item.start + item.len);
                let (mut all, mut drawn) = (0, 0);
                for item in ui.plan().iter().filter(|i| !i.is_turned()) {
                    let c = item.clip;
                    let scissor = [c.x, c.y, c.right(), c.bottom()].map(|v| (v * ui.scale()).max(0.) as usize);
                    let view = View::new(scissor, ui.scale(), [item.offset.x, item.offset.y], item.zoom);
                    let blocks = &renderer.layers[item.layer as usize].buffers[0].blocks;
                    all += item.len;
                    drawn += blocks::runs(blocks, ends(item), view, pipeline_for).map(|(_, len, _)| len).sum::<u32>();
                }
                assert!(all > 1500 && drawn * 4 < all, "{drawn} of {all} instances are drawn");
            },
        );
    }

    /// Square boxes with no border, large and small, over and under each other and text: with
    /// their edges along the pixels, at a fraction, scaled, and cut by a clip that ends at
    /// a whole pixel, at half of one and at a fraction.
    fn square_page(backdrop: u32) -> El {
        let fill =
            |x: f32, y: f32, w: f32, h: f32, colour: u32| div().absolute().left(x).top(y).w(w).h(h).bg(rgb(colour));
        let cut = |x: f32, y: f32, w: f32, h: f32| div().absolute().left(x).top(y).w(w).h(h).overflow_hidden();
        div()
            .size_full()
            .bg(rgb(backdrop))
            .child(text("under all of them").absolute().left(4.).top(30.).text_color(rgb(0xc02020)))
            .child(fill(2., 2., 200., 200., 0xe8f0ff))
            .child(text("over one").absolute().left(4.).top(14.).text_color(rgb(0x102030)))
            .child(fill(10.4, 40.7, 150., 140., 0xffe0c0))
            .child(cut(20., 50., 131., 140.).child(fill(-10., -10., 160., 170., 0xc0d0e0)))
            .child(cut(30.5, 60.25, 130.5, 135.5).child(fill(0., 0., 170., 170., 0xd0c0f0)))
            .child(cut(40.3, 70.6, 140.4, 130.9).child(fill(-4., 0., 170., 170., 0x40a060)))
            .child(
                div()
                    .absolute()
                    .left(50.)
                    .top(80.)
                    .w(130.)
                    .h(130.)
                    .scale(1.13)
                    .child(fill(3., 2., 129., 128., 0x203040)),
            )
            .child(fill(70., 100., 20., 12., 0xf0c040))
            .child(text("on top").absolute().left(74.).top(120.).text_color(rgb(0xf0f0f0)))
            .child(div().absolute().size_full().layer().opacity(0.6).child(fill(90., 130., 129., 129., 0x806020)))
    }

    #[test]
    fn a_box_that_only_the_solid_pass_draws_has_all_its_pixels() {
        shortcuts_change_no_pixel(
            |_, backdrop| square_page(backdrop),
            |_, renderer| {
                assert!(
                    renderer.layers.iter().flat_map(|l| &l.buffers).any(solid_block),
                    "no box is in the solid pass"
                );
            },
        );
    }

    #[test]
    fn a_clip_leaves_the_pixels_with_their_centre_inside_it() {
        // Fills, a gradient and an image, each larger than its clip on every side.
        let clips =
            [(4., 3., 40., 20.), (50.5, 3.25, 40.5, 20.5), (100.3, 2.6, 40.4, 20.9), (150.7, 3.49, 20.02, 20.3)];
        for scale in [1., 1.5, 2., 3.] {
            let mut renderer = Renderer::new().unwrap();
            let text = crate::CoreText::new(&renderer);
            let mut ui = Ui::new(Box::new(text), size(200., 100.), scale, div().size_full());
            let image = ui.add_image(organza::Image::new(2, 2, [[9, 9, 9, 255]; 4].concat()).unwrap());
            let inside = |row: usize| {
                let place = div().absolute().left(-9.).top(-9.).w(80.).h(60.);
                match row {
                    0 => place.bg(rgb(0x090909)),
                    1 => place.bg_gradient(30., rgb(0x090909), rgb(0x090909)),
                    _ => place.child(img(image).size_full()),
                }
            };
            let holes = (0..3).flat_map(|row| clips.map(|c| (row, c)));
            let page = div().size_full().bg(rgb(0xffffff)).children(holes.clone().map(|(row, (x, y, w, h))| {
                let hole = div().absolute().left(x).top(y + row as f32 * 30.).w(w).h(h).overflow_hidden();
                hole.child(inside(row))
            }));
            let root = ui.root();
            ui.append(root, page);
            ui.prepare();
            let (w, h) = ((200. * scale) as usize, (100. * scale) as usize);
            let bytes = renderer.capture(&ui, w, h).unwrap();
            for (at, pixel) in bytes.chunks(4).enumerate() {
                let (x, y) = ((at % w) as f32 + 0.5, (at / w) as f32 + 0.5);
                let dark = holes.clone().any(|(row, (l, t, w, h))| {
                    let t = t + row as f32 * 30.;
                    x >= l * scale && x < (l + w) * scale && y >= t * scale && y < (t + h) * scale
                });
                let wanted = if dark { [9, 9, 9, 255] } else { [255; 4] };
                assert_eq!(pixel, wanted, "the pixel at {x}, {y} at scale {scale}");
            }
        }
    }

    #[test]
    fn a_clip_does_not_move_what_it_cuts() {
        for scale in [1., 1.5, 2., 3.] {
            let (w, h) = ((120. * scale) as usize, (40. * scale) as usize);
            let draw = |clipped: bool| {
                let mut renderer = Renderer::new().unwrap();
                let text = crate::CoreText::new(&renderer);
                let mut ui = Ui::new(Box::new(text), size(120., 40.), scale, div().size_full());
                let hole = div().absolute().left(12.).top(8.).w(76.).h(12.);
                let hole = if clipped { hole.overflow_hidden() } else { hole };
                let line =
                    organza::text("Agfm \u{1F600} 0123456").absolute().left(-5.).top(-4.).text_color(rgb(0x102030));
                let mark = div().absolute().left(50.4).top(-6.3).w(20.).h(24.).rounded(7.).border(1.5);
                let mark = mark.border_color(rgb(0xc02020)).bg_gradient(30., rgb(0xff0000), rgb(0x00ff00));
                let root = ui.root();
                ui.append(root, div().size_full().bg(rgb(0xffffff)).child(hole.child(mark).child(line)));
                ui.prepare();
                renderer.capture(&ui, w, h).unwrap()
            };
            let (cut, free) = (draw(true), draw(false));
            let (mut inside, mut outside) = (0, 0);
            for (at, (cut, free)) in cut.chunks(4).zip(free.chunks(4)).enumerate() {
                let (x, y) = ((at % w) as f32 / scale, (at / w) as f32 / scale);
                if (12. ..88.).contains(&x) && (8. ..20.).contains(&y) {
                    // The place in a picture or a gradient is counted from another corner, so it may round otherwise.
                    let far = cut.iter().zip(free).any(|(a, b)| a.abs_diff(*b) > 1);
                    assert!(!far, "{cut:?} is not {free:?} at {x}, {y} at scale {scale}");
                    inside += usize::from(free != [255; 4]);
                } else {
                    assert_eq!(cut, [255; 4], "outside the clip at {x}, {y} at scale {scale}");
                    outside += usize::from(free != [255; 4]);
                }
            }
            assert!(inside > 100 && outside > 20, "{inside} pixels drawn inside the clip and {outside} outside");
        }
    }

    #[test]
    fn calls_past_the_depth_numbers_keep_their_order() {
        let fill = |x: f32, w: f32, colour: u32| div().absolute().left(x).top(0.).w(w).h(150.).bg(rgb(colour));
        let layer = |x: f32, colour: u32, more: usize| {
            let dots = (0..more).map(move |n| fill(x + (n % 100) as f32, 1., colour + 0x20).h(2.));
            div().absolute().size_full().layer().child(fill(x, 150., colour)).children(dots)
        };
        // The second layer takes most of the numbers, too few are left for the third, and the last gets some again.
        let counts = [3, 40_000, 40_000, 5];
        let page = || {
            let layers =
                counts.iter().enumerate().map(|(n, &more)| layer(n as f32 * 15., 0x304050 * (n as u32 + 1), more));
            div().size_full().bg(rgb(0xffffff)).children(layers)
        };
        let draw = |solids: bool| {
            let mut renderer = Renderer::new().unwrap();
            renderer.shortcuts.solids = solids;
            let text = crate::CoreText::new(&renderer);
            let mut ui = Ui::new(Box::new(text), size(220., 160.), 1., div().size_full());
            let root = ui.root();
            ui.append(root, page());
            ui.prepare();
            let mut draws = Vec::new();
            renderer.draws(&ui, 0, (220, 160), true, &mut draws);
            let passes: Vec<bool> = draws.iter().map(|d| d.solid).collect();
            (renderer.capture(&ui, 220, 160).unwrap(), passes)
        };
        let ((with, passes), (without, _)) = (draw(true), draw(false));
        assert_eq!(passes, [true, true, false, true]);
        assert!(with == without, "a layer is over one that comes after it");
    }

    #[test]
    fn no_two_calls_share_a_depth_number() {
        let fill =
            |x: f32, y: f32, w: f32, h: f32, colour: u32| div().absolute().left(x).top(y).w(w).h(h).bg(rgb(colour));
        let layer = || div().absolute().size_full().layer();
        // Text and small boxes, each a call without a large box, then layers whose first instance is one over them.
        let page = || {
            div()
                .size_full()
                .bg(rgb(0xffffff))
                .child(layer().child(text("under the box").absolute().left(20.).top(20.).text_color(rgb(0xc02020))))
                .child(layer().children((0..6).map(|n| fill(10. + n as f32 * 30., 40., 20., 20., 0x208040))))
                .child(layer().child(fill(5., 5., 150., 140., 0x304050)).child(fill(30., 60., 9., 9., 0xf0c040)))
                .child(layer().child(text("between them").absolute().left(60.).top(80.).text_color(rgb(0xf0f0f0))))
                .child(layer().child(fill(50., 30., 150., 120., 0xe0d0c0)))
        };
        let draw = |solids: bool| {
            let mut renderer = Renderer::new().unwrap();
            renderer.shortcuts.solids = solids;
            let text = crate::CoreText::new(&renderer);
            let mut ui = Ui::new(Box::new(text), size(220., 160.), 1., div().size_full());
            let root = ui.root();
            ui.append(root, page());
            ui.prepare();
            let mut draws = Vec::new();
            renderer.draws(&ui, 0, (220, 160), true, &mut draws);
            let numbers: Vec<_> = draws.iter().map(|d| (d.solid, d.uniforms.c[3] as usize, d.len)).collect();
            (renderer.capture(&ui, 220, 160).unwrap(), numbers)
        };
        let ((with, numbers), (without, _)) = (draw(true), draw(false));
        assert_eq!(numbers.iter().map(|n| n.0).collect::<Vec<_>>(), [false, false, true, false, true]);
        for pair in numbers.windows(2) {
            let (solid, number, len) = pair[0];
            assert!(pair[1].1 >= number + if solid { len } else { 1 }, "two calls share a number: {numbers:?}");
        }
        assert!(with == without, "a layer is over one that comes after it");
    }

    #[test]
    fn boxes_with_many_hidden_ones_between_them_keep_their_order() {
        let page = |_, backdrop: u32| {
            let fill = |x: f32, y: f32, side: f32, colour: u32| {
                div().absolute().left(x).top(y).w(side).h(side).bg(rgb(colour))
            };
            // The first large box is the last of the first block, the second comes early in a later run.
            div()
                .size_full()
                .layer()
                .bg(rgb(backdrop))
                .children((0..14).map(|n| fill(n as f32 * 15., 2., 9., 0x804020)))
                .child(fill(10., 10., 150., 0xc03040))
                .children((0..200).map(|n| fill(9000., n as f32 * 10., 9., 0x804020)))
                .child(fill(50., 50., 150., 0x305080))
                .children((0..5).map(|n| fill(60. + n as f32 * 20., 80., 15., 0xffe0c0)))
        };
        shortcuts_change_no_pixel(page, |_, renderer| {
            let blocks =
                &renderer.layers.iter().flat_map(|l| &l.buffers).max_by_key(|b| b.blocks.len()).unwrap().blocks;
            let solid = |b: &&blocks::Block| b.kinds & SOLID != 0;
            assert!(blocks.len() > 10 && blocks.iter().filter(solid).count() == 2, "one large box in each run");
        });
    }

    #[test]
    fn a_patch_notes_its_block_again() {
        let quad = |x: f32| Instance {
            rect: [x, 0., 5., 5.],
            clip: organza::scene::NO_CLIP,
            color: 0xff00_0000,
            ..Default::default()
        };
        let mut all: Vec<Instance> = (0..40).map(|n| quad(n as f32 * 10.)).collect();
        let (mut blocks, mut rings) = (Vec::new(), Vec::new());
        note(&all, std::slice::from_ref(&(0..40)), &mut blocks, &mut rings);
        let bounds = |blocks: &[blocks::Block]| blocks.iter().map(|b| (b.bounds[0], b.bounds[2])).collect::<Vec<_>>();
        assert_eq!(bounds(&blocks), [(0., 155.), (160., 315.), (320., 395.)]);
        all[17] = quad(900.);
        all[18].kind = KIND_GLYPH;
        all[39] = quad(-4.);
        note(&all, &[17..18, 18..19, 39..40], &mut blocks, &mut rings);
        assert_eq!(bounds(&blocks), [(0., 155.), (160., 905.), (-4., 385.)]);
        assert_eq!(blocks[1].kinds, bit(KIND_QUAD) | bit(KIND_GLYPH));
        all[17] = quad(170.);
        note(&all, std::slice::from_ref(&(17..18)), &mut blocks, &mut rings);
        assert_eq!(bounds(&blocks)[1], (160., 315.), "it shrinks again");
        note(&all[..20], &[], &mut blocks, &mut rings);
        assert_eq!(blocks.len(), 2, "a shorter layer has fewer blocks");
    }

    #[test]
    fn an_arc_shows_every_pixel_of_its_ring_between_its_ends() {
        use std::f32::consts::TAU;
        // The share of a pixel that an arc covers, as the shader has it, for a pixel `x`, `y` from its centre.
        let cover = |x: f32, y: f32, radius: f32, half: f32, start: f32, sweep: f32| {
            let len = x.hypot(y);
            let turn = (x.atan2(-y) - start).rem_euclid(TAU);
            let edge = if turn <= sweep { -turn.min(sweep - turn) } else { (turn - sweep).min(TAU - turn) };
            (0.5 - ((len - radius).abs() - half).max(edge * len)).clamp(0., 1.)
        };
        const SIDE: usize = 64;
        let mut renderer = Renderer::new().unwrap();
        for (radius, width) in [(20., 6.), (12., 24.), (25.5, 1.)] {
            for start in 0..16 {
                for sweep in [0.02f32, 0.4, 1.3, 2.5, 3.2, 4.6, 6., TAU] {
                    let (start, c) = (start as f32 * TAU / 16. + 0.01, 31.7);
                    let arc = canvas(move |canvas| {
                        canvas.arc(point(c, c), radius, start, sweep, width, rgb(0xffffff));
                    });
                    let root = div().size_full().bg(rgb(0x000000)).child(arc.size_full());
                    let mut ui = Ui::new(Box::new(FakeText::default()), size(SIDE as f32, SIDE as f32), 1., root);
                    ui.prepare();
                    // The buffers of the page before, which has the same version, are not this one's.
                    renderer.trim(Trim::Idle);
                    let pixels = renderer.capture(&ui, SIDE, SIDE).unwrap();
                    for (at, pixel) in pixels.chunks(4).enumerate() {
                        let (x, y) = ((at % SIDE) as f32 + 0.5 - c, (at / SIDE) as f32 + 0.5 - c);
                        let want = cover(x, y, radius, width / 2., start, sweep) * 255.;
                        assert!(
                            (f32::from(pixel[0]) - want).abs() <= 2.,
                            "radius {radius} width {width} start {start} sweep {sweep}: {} and not {want} at {x}, {y}",
                            pixel[0]
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_turned_call_is_drawn_whole_and_its_pixels_stay() {
        shortcuts_change_no_pixel(
            |_, backdrop| turned_page(backdrop),
            |ui, renderer| {
                let large = |item: &organza::scene::DrawItem| {
                    let buffers = &renderer.layers[item.layer as usize].buffers;
                    buffers.iter().any(|b| solid_block(b) && !b.rings.is_empty())
                };
                let straight = |item: &organza::scene::DrawItem| item.turn == [1., 0.];
                let plan = ui.plan();
                assert!(plan.iter().any(|i| large(i) && !i.is_turned()), "no call that is not turned has both");
                assert!(plan.iter().any(|i| large(i) && !straight(i)), "no turned call has both");
                assert!(plan.iter().any(|i| large(i) && straight(i) && i.cut.is_some()), "no straight call has a cut");
            },
        );
    }

    #[test]
    fn a_call_runs_the_first_pipeline_that_holds_its_kinds() {
        assert_eq!(pipeline_for(bit(KIND_QUAD)), 0);
        assert_eq!(pipeline_for(bit(KIND_GLYPH) | SOLID), 0);
        assert_eq!(pipeline_for(bit(KIND_QUAD) | bit(KIND_SHADOW)), 1);
        assert_eq!(pipeline_for(bit(KIND_ARC)), 2);
        assert_eq!(pipeline_for(bit(KIND_SHADOW) | bit(KIND_ARC)), 3);
        assert_eq!(pipeline_for(bit(KIND_IMAGE)), 3);
        assert_eq!(pipeline_for(0), 0);
    }

    #[test]
    fn only_a_large_middle_is_a_ring_or_marks_its_layer_solid() {
        let quad = |w: f32, h: f32, color: u32, border: f32, r: f32| Instance {
            rect: [0., 0., w, h],
            data: [r; 4],
            clip: organza::scene::NO_CLIP,
            color,
            border_color: 0xff00_0000,
            border,
            kind: KIND_QUAD,
        };
        let kinds = |i: Instance| {
            let mut rings = Vec::new();
            let kinds = kinds_in(&[i], 0..1, &mut rings);
            (kinds, !rings.is_empty())
        };
        assert_eq!(kinds(quad(200., 200., 0, 1., 4.)), (bit(KIND_QUAD), true));
        let odd = |kind: u32| kinds(Instance { kind, ..quad(9., 9., 0, 0., 0.) }).0;
        assert_eq!((odd(28), odd(29), odd(30)), (bit(28), u32::MAX, u32::MAX), "the bits of `TURNED` and `SOLID`");
        assert_eq!(kinds(quad(200., 200., 0xff00_0000, 1., 4.)), (bit(KIND_QUAD) | SOLID, false), "a fill");
        assert_eq!(kinds(quad(200., 200., 0xfe00_0000, 1., 4.)), (bit(KIND_QUAD), false), "a fill that is not opaque");
        assert_eq!(kinds(quad(200., 60., 0xff00_0000, 0., 4.)), (bit(KIND_QUAD), false), "a small fill");
        assert_eq!(kinds(quad(200., 200., 0, 0., 4.)), (bit(KIND_QUAD), false), "no border");
        assert_eq!(kinds(quad(200., 60., 0, 1., 4.)), (bit(KIND_QUAD), false), "a small middle");
        assert_eq!(
            kinds(quad(200., 200., 0, 1., 40.)),
            (bit(KIND_QUAD), false),
            "a large corner makes the middle small"
        );
        assert_eq!(kinds(Instance { kind: 40, ..quad(1., 1., 0, 0., 0.) }), (u32::MAX, false), "a kind past the bits");
    }

    #[test]
    fn rings_are_kept_in_order_and_follow_the_changes() {
        let quad = |w: f32| Instance {
            rect: [0., 0., w, 200.],
            data: [0.; 4],
            clip: organza::scene::NO_CLIP,
            color: 0,
            border_color: 0xff00_0000,
            border: 1.,
            kind: KIND_QUAD,
        };
        let mut all = [quad(200.), quad(5.), quad(200.), quad(5.), quad(200.)];
        let mut rings = Vec::new();
        kinds_in(&all, 0..5, &mut rings);
        assert_eq!(rings, [0, 2, 4]);
        all[1] = quad(200.);
        all[2] = quad(5.);
        kinds_in(&all, 1..3, &mut rings);
        assert_eq!(rings, [0, 1, 4], "one came, one went, the others stay");
    }

    #[test]
    fn the_sides_of_a_ring_hold_each_pixel_outside_the_middle_once() {
        let whole = [2, 3, 12, 11];
        for hole in [
            [5, 5, 8, 9],
            [0, 0, 6, 6],
            [2, 3, 12, 11],
            [0, 0, 99, 99],
            [10, 9, 99, 99],
            [6, 6, 6, 9],
            [9, 9, 4, 4],
            [20, 20, 30, 30],
            [0, 5, 99, 7],
        ] {
            let inside = |r: [usize; 4], x: usize, y: usize| x >= r[0] && x < r[2] && y >= r[1] && y < r[3];
            for (x, y) in (0..40).flat_map(|x| (0..40).map(move |y| (x, y))) {
                let times = around(whole, hole).into_iter().filter(|&r| inside(r, x, y)).count();
                let want = usize::from(inside(whole, x, y) && !inside(hole, x, y));
                assert_eq!(times, want, "pixel {x}, {y} around {hole:?}");
            }
        }
    }

    #[test]
    fn a_call_is_cut_around_its_rings_and_draws_every_instance_once() {
        let parts = |start, len, rings: &[u32]| super::parts(start, len, rings).collect::<Vec<_>>();
        assert_eq!(parts(3, 4, &[]), [(3, 4, false)]);
        assert_eq!(parts(3, 4, &[0, 2, 7]), [(3, 4, false)], "rings outside the call");
        assert_eq!(parts(3, 4, &[3]), [(3, 1, true), (4, 3, false)]);
        assert_eq!(parts(3, 4, &[6]), [(3, 3, false), (6, 1, true)]);
        assert_eq!(parts(0, 5, &[1, 2, 4]), [(0, 1, false), (1, 1, true), (2, 1, true), (3, 1, false), (4, 1, true)]);
    }
}

#[cfg(test)]
mod props {
    use super::clamp_range;

    // 65aeb3d: a draw call asked for more instances than the layer had uploaded.
    #[test]
    fn a_draw_range_is_the_part_of_it_that_was_uploaded() {
        let mut x = 0x2545_F491_4F6C_DD1Du64;
        let mut next = move |n: u32| {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x % u64::from(n)) as u32
        };
        for _ in 0..2000 {
            let (start, len, count) = (next(50), next(50), next(50));
            let want = (start < count && len > 0).then(|| (start, len.min(count - start)));
            assert_eq!(clamp_range(start, len, count), want, "range {start}+{len} of {count}");
        }
    }
}
