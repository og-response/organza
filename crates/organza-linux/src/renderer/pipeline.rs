//! The shaders, and the states that stay the same for every frame.

use std::ptr;

use organza::scene::{KIND_ARC, KIND_GLYPH, KIND_IMAGE, KIND_POLY4, KIND_QUAD, KIND_SEGMENT, KIND_SHADOW};
use organza_shell::layers::INSTANCE_SIZE;

use super::gpu::{Format, Gpu, Owned, Texture};
use crate::sys::vulkan::{self as vk, Failed, kind};

/// The bit of a kind of instance in a set of kinds.
const fn bit(kind: u32) -> u32 {
    1 << kind
}

/// The set of every kind there is.
const EVERY: u32 = 0x3ff;

/// A shader as it is in `shaders`: the SPIR-V, and what a test makes it from.
pub struct Shader {
    pub code: &'static [u8],
    /// The entry point, which the code has under this name.
    pub entry: &'static std::ffi::CStr,
    #[cfg(test)]
    pub name: &'static str,
    /// The kinds a fragment shader draws.
    pub kinds: u32,
}

macro_rules! shader {
    ($name:literal, $entry:literal, $kinds:expr) => {
        Shader {
            code: include_bytes!(concat!("../shaders/", $name, ".spv")),
            entry: $entry,
            #[cfg(test)]
            name: $name,
            kinds: $kinds,
        }
    };
}

/// The vertex shaders: for upright calls and for turned ones.
pub static VERTEX: [Shader; 2] = [shader!("place", c"place", EVERY), shader!("place_turned", c"place_turned", EVERY)];

/// The fragment shaders: for upright calls, for turned ones, and then the narrow
/// ones, which upright calls run on a device whose pixels the CPU shades. There a
/// shader with fewer kinds shades a pixel faster.
pub static FRAGMENT: [Shader; 6] = [
    shader!("every", c"shape", EVERY),
    shader!("turned", c"shape_turned", EVERY),
    shader!("text", c"shape", bit(KIND_QUAD) | bit(KIND_GLYPH)),
    shader!("shadow", c"shape", bit(KIND_QUAD) | bit(KIND_GLYPH) | bit(KIND_SHADOW)),
    shader!("line", c"shape", bit(KIND_QUAD) | bit(KIND_GLYPH) | bit(KIND_SEGMENT) | bit(KIND_POLY4) | bit(KIND_ARC)),
    shader!("image", c"shape", bit(KIND_IMAGE)),
];

/// The indices in [`FRAGMENT`] of the shader for upright calls and of that for turned ones.
pub const EVERYTHING: usize = 0;
pub const TURNED: usize = 1;
/// The index of the first narrow shader.
const NARROW: usize = 2;

/// The bit of images, which a call of its own draws.
pub const IMAGES: u32 = bit(KIND_IMAGE);

/// The index in [`FRAGMENT`] of the shader that draws `kinds` in an upright call: the
/// first narrow one with all of them, or the one with every kind.
pub fn shader_for(is_software: bool, kinds: u32) -> usize {
    let narrow = if is_software { NARROW..FRAGMENT.len() } else { 0..0 };
    narrow.into_iter().find(|&n| kinds & !FRAGMENT[n].kinds == 0).unwrap_or(EVERYTHING)
}

/// The numbers of a call, and then those of its frame: see `Call` in the shader.
pub type Numbers<const N: usize> = [[f32; 4]; N];
pub const CALL_NUMBERS: usize = 5;
pub const FRAME_NUMBERS: usize = 2;
/// The bytes of all of them, which are fewer than the 128 that every device takes.
const NUMBERS: usize = (CALL_NUMBERS + FRAME_NUMBERS) * size_of::<[f32; 4]>();

/// How a target is drawn into: over what it holds, or after a clear.
pub struct Passes {
    pub keep: Owned<vk::RenderPass>,
    pub clear: Owned<vk::RenderPass>,
}

/// The shaders and the states of a device, for targets of one format.
pub struct Pipelines {
    gpu: Gpu,
    _sampler: Owned<vk::Sampler>,
    /// What binds the two atlases with the sampler, and what binds an image.
    pub atlases: Sets,
    pub images: Sets,
    layout: Owned<vk::PipelineLayout>,
    pub passes: Passes,
    /// One for each of [`FRAGMENT`], made when it is needed first.
    made: [Option<Owned<vk::Pipeline>>; FRAGMENT.len()],
}

/// The fields of an instance.
const FIELDS: [(u32, u32); 7] = [
    (vk::FORMAT_R32G32B32A32_SFLOAT, 0),
    (vk::FORMAT_R32G32B32A32_SFLOAT, 16),
    (vk::FORMAT_R32G32B32A32_SFLOAT, 32),
    (vk::FORMAT_R8G8B8A8_UNORM, 48),
    (vk::FORMAT_R8G8B8A8_UNORM, 52),
    (vk::FORMAT_R32_SFLOAT, 56),
    (vk::FORMAT_R32_UINT, 60),
];

impl Pipelines {
    /// The states of `gpu` for targets of `format`. The shaders come later, each when it is needed.
    pub fn new(gpu: &Gpu, format: Format) -> Result<Pipelines, Failed> {
        let sampler = sampler(gpu)?;
        let texture = |binding: u32| vk::LayoutBinding {
            binding,
            holds: vk::HOLDS_SAMPLED_IMAGE,
            count: 1,
            stages: vk::SHADER_FRAGMENT,
            ..Default::default()
        };
        let fixed = sampler.raw();
        let read = vk::LayoutBinding { binding: 2, holds: vk::HOLDS_SAMPLER, samplers: &fixed, ..texture(2) };
        let atlases = Sets::new(gpu, &[texture(0), texture(1), read])?;
        let images = Sets::new(gpu, &[texture(0)])?;
        let sets = [atlases.layout.raw(), images.layout.raw()];
        let numbers = vk::PushRange { stages: vk::SHADER_VERTEX, offset: 0, size: NUMBERS as u32 };
        let info = vk::PipelineLayoutInfo {
            kind: kind::PIPELINE_LAYOUT,
            set_count: sets.len() as u32,
            sets: sets.as_ptr(),
            push_count: 1,
            push: &numbers,
            ..Default::default()
        };
        // SAFETY: the description is whole, and all it points at outlives the call.
        let layout = gpu.own(
            "vkCreatePipelineLayout",
            |table, device, out| unsafe { (table.create_pipeline_layout)(device, &info, ptr::null(), out) },
            |table| table.destroy_pipeline_layout,
        )?;
        let passes = Passes::new(gpu, format, vk::LAYOUT_TRANSFER_SRC)?;
        Ok(Pipelines { gpu: gpu.clone(), _sampler: sampler, atlases, images, layout, passes, made: Default::default() })
    }

    pub fn layout(&self) -> vk::PipelineLayout {
        self.layout.raw()
    }

    /// The pipeline with the shader `index` of [`FRAGMENT`].
    pub fn get(&mut self, index: usize) -> Result<vk::Pipeline, Failed> {
        if let Some(pipeline) = &self.made[index] {
            return Ok(pipeline.raw());
        }
        let vertex = &VERTEX[usize::from(index == TURNED)];
        let pipeline = pipeline(&self.gpu, self.layout.raw(), self.passes.clear.raw(), [vertex, &FRAGMENT[index]])?;
        Ok(self.made[index].insert(pipeline).raw())
    }
}

/// Makes the module of a shader, which a pipeline needs only while it is made.
fn module(gpu: &Gpu, shader: &Shader) -> Result<Owned<vk::ShaderModule>, Failed> {
    let words = shader.code.as_chunks().0.iter().map(|&word| u32::from_le_bytes(word));
    let code: Vec<u32> = words.collect();
    let info =
        vk::ShaderInfo { kind: kind::SHADER, bytes: size_of_val(&code[..]), code: code.as_ptr(), ..Default::default() };
    // SAFETY: the code is as long as said, and a test keeps it what the compiler made.
    gpu.own(
        "vkCreateShaderModule",
        |table, device, out| unsafe { (table.create_shader)(device, &info, ptr::null(), out) },
        |table| table.destroy_shader,
    )
}

/// The pipeline of two shaders, for passes that go with `pass`.
fn pipeline(
    gpu: &Gpu,
    layout: vk::PipelineLayout,
    pass: vk::RenderPass,
    shaders: [&Shader; 2],
) -> Result<Owned<vk::Pipeline>, Failed> {
    let modules = [module(gpu, shaders[0])?, module(gpu, shaders[1])?];
    let stage = |index: usize, stage: u32| vk::StageInfo {
        kind: kind::STAGE,
        stage,
        module: modules[index].raw(),
        entry: shaders[index].entry.as_ptr(),
        ..Default::default()
    };
    let stages = [stage(0, vk::SHADER_VERTEX), stage(1, vk::SHADER_FRAGMENT)];
    let binding = vk::VertexBinding { binding: 0, stride: INSTANCE_SIZE as u32, rate: vk::PER_INSTANCE };
    let mut fields = [vk::VertexAttribute::default(); FIELDS.len()];
    for (location, (field, (format, offset))) in fields.iter_mut().zip(FIELDS).enumerate() {
        *field = vk::VertexAttribute { location: location as u32, binding: 0, format, offset };
    }
    let input = vk::VertexInputInfo {
        kind: kind::VERTEX_INPUT,
        binding_count: 1,
        bindings: &binding,
        attribute_count: fields.len() as u32,
        attributes: fields.as_ptr(),
        ..Default::default()
    };
    let assembly = vk::AssemblyInfo { kind: kind::ASSEMBLY, topology: vk::TRIANGLE_STRIP, ..Default::default() };
    let viewport = vk::ViewportInfo { kind: kind::VIEWPORT, viewport_count: 1, scissor_count: 1, ..Default::default() };
    // Filled triangles that face any way.
    let raster = vk::RasterInfo { kind: kind::RASTER, line_width: 1., ..Default::default() };
    let samples = vk::SamplesInfo { kind: kind::SAMPLES, samples: vk::ONE_SAMPLE, ..Default::default() };
    // Lays premultiplied colours over what is there.
    let over = vk::BlendTarget {
        enable: 1,
        source: vk::BLEND_ONE,
        target: vk::BLEND_ONE_MINUS_SRC_ALPHA,
        source_alpha: vk::BLEND_ONE,
        target_alpha: vk::BLEND_ONE_MINUS_SRC_ALPHA,
        write: 0xf,
        ..Default::default()
    };
    let blend = vk::BlendInfo { kind: kind::BLEND, count: 1, targets: &over, ..Default::default() };
    let states = [vk::DYNAMIC_VIEWPORT, vk::DYNAMIC_SCISSOR];
    let dynamic = vk::DynamicInfo { kind: kind::DYNAMIC, count: 2, states: states.as_ptr(), ..Default::default() };
    let info = vk::PipelineInfo {
        kind: kind::PIPELINE,
        stage_count: 2,
        stages: stages.as_ptr(),
        input: &input,
        assembly: &assembly,
        viewport: &viewport,
        raster: &raster,
        samples: &samples,
        blend: &blend,
        dynamic: &dynamic,
        layout,
        pass,
        ..Default::default()
    };
    // SAFETY: the description is whole, and all it points at outlives the call.
    gpu.own(
        "vkCreateGraphicsPipelines",
        |table, device, out| unsafe {
            (table.create_pipelines)(device, vk::PipelineCache::default(), 1, &info, ptr::null(), out)
        },
        |table| table.destroy_pipeline,
    )
}

/// Reads a texture between its texels, and outside of it its edge.
fn sampler(gpu: &Gpu) -> Result<Owned<vk::Sampler>, Failed> {
    let info = vk::SamplerInfo {
        kind: kind::SAMPLER,
        mag: vk::FILTER_LINEAR,
        min: vk::FILTER_LINEAR,
        address: [vk::ADDRESS_CLAMP_TO_EDGE; 3],
        max_anisotropy: 1.,
        ..Default::default()
    };
    // SAFETY: the description is whole.
    gpu.own(
        "vkCreateSampler",
        |table, device, out| unsafe { (table.create_sampler)(device, &info, ptr::null(), out) },
        |table| table.destroy_sampler,
    )
}

impl Passes {
    /// The passes for targets of `format`, which are in the layout `after` before and after each.
    pub fn new(gpu: &Gpu, format: Format, after: u32) -> Result<Passes, Failed> {
        let pass = |load: u32, before: u32| {
            let target = vk::Attachment {
                format: format.id(),
                samples: vk::ONE_SAMPLE,
                load,
                store: vk::STORE_KEEP,
                stencil_load: vk::LOAD_ANY,
                stencil_store: vk::STORE_ANY,
                before,
                after,
                ..Default::default()
            };
            let colour = vk::AttachmentReference { index: 0, layout: vk::LAYOUT_COLOUR_TARGET };
            let subpass = vk::Subpass { colour_count: 1, colours: &colour, ..Default::default() };
            // The target was copied from before, and is after.
            let drawn = vk::ACCESS_COLOUR_READ | vk::ACCESS_COLOUR_WRITE;
            let dependencies = [
                vk::Dependency {
                    from: vk::EXTERNAL,
                    to: 0,
                    from_stages: vk::STAGE_TRANSFER | vk::STAGE_COLOUR_OUTPUT,
                    to_stages: vk::STAGE_COLOUR_OUTPUT,
                    from_access: vk::ACCESS_COLOUR_WRITE,
                    to_access: drawn,
                    flags: 0,
                },
                vk::Dependency {
                    from: 0,
                    to: vk::EXTERNAL,
                    from_stages: vk::STAGE_COLOUR_OUTPUT,
                    to_stages: vk::STAGE_TRANSFER,
                    from_access: drawn,
                    to_access: vk::ACCESS_TRANSFER_READ,
                    flags: 0,
                },
            ];
            let info = vk::RenderPassInfo {
                kind: kind::RENDER_PASS,
                attachment_count: 1,
                attachments: &target,
                subpass_count: 1,
                subpasses: &subpass,
                dependency_count: dependencies.len() as u32,
                dependencies: dependencies.as_ptr(),
                ..Default::default()
            };
            // SAFETY: the description is whole, and all it points at outlives the call.
            gpu.own(
                "vkCreateRenderPass",
                |table, device, out| unsafe { (table.create_render_pass)(device, &info, ptr::null(), out) },
                |table| table.destroy_render_pass,
            )
        };
        Ok(Passes { keep: pass(vk::LOAD_KEEP, after)?, clear: pass(vk::LOAD_CLEAR, vk::LAYOUT_UNDEFINED)? })
    }

    /// What these passes draw through into the picture of `size` that `view` sees.
    pub fn framebuffer(
        &self,
        gpu: &Gpu,
        view: vk::ImageView,
        size: (usize, usize),
    ) -> Result<Owned<vk::Framebuffer>, Failed> {
        let info = vk::FramebufferInfo {
            kind: kind::FRAMEBUFFER,
            pass: self.clear.raw(),
            count: 1,
            views: &view,
            width: size.0 as u32,
            height: size.1 as u32,
            layers: 1,
            ..Default::default()
        };
        // SAFETY: the description is whole, and the view is one of the device's.
        gpu.own(
            "vkCreateFramebuffer",
            |table, device, out| unsafe { (table.create_framebuffer)(device, &info, ptr::null(), out) },
            |table| table.destroy_framebuffer,
        )
    }
}

/// The descriptor sets of one layout: what a draw call reads its textures through.
pub struct Sets {
    gpu: Gpu,
    layout: Owned<vk::DescriptorSetLayout>,
    /// What one set holds.
    holds: Vec<vk::PoolSize>,
    /// The sets of the last pool that nobody took.
    left: u32,
    pools: Vec<Owned<vk::DescriptorPool>>,
    /// The sets that were given back.
    free: Vec<vk::DescriptorSet>,
}

impl Sets {
    fn new(gpu: &Gpu, bindings: &[vk::LayoutBinding]) -> Result<Sets, Failed> {
        let info = vk::SetLayoutInfo {
            kind: kind::SET_LAYOUT,
            count: bindings.len() as u32,
            bindings: bindings.as_ptr(),
            ..Default::default()
        };
        // SAFETY: the description is whole, and all it points at outlives the call.
        let layout = gpu.own(
            "vkCreateDescriptorSetLayout",
            |table, device, out| unsafe { (table.create_set_layout)(device, &info, ptr::null(), out) },
            |table| table.destroy_set_layout,
        )?;
        let holds = bindings.iter().map(|b| vk::PoolSize { holds: b.holds, count: b.count }).collect();
        Ok(Sets { gpu: gpu.clone(), layout, holds, left: 0, pools: Vec::new(), free: Vec::new() })
    }

    /// A set, each of whose textures [`Sets::point`] has to say before it is used.
    pub fn take(&mut self) -> Result<vk::DescriptorSet, Failed> {
        if let Some(set) = self.free.pop() {
            return Ok(set);
        }
        if self.left == 0 {
            let sets = 4u32 << (2 * self.pools.len()).min(8);
            self.pools.push(self.pool(sets)?);
            self.left = sets;
        }
        let layout = self.layout.raw();
        let pool = self.pools.last().expect("a pool with sets left").raw();
        let info = vk::SetInfo { kind: kind::SET, pool, count: 1, layouts: &layout, ..Default::default() };
        let (table, device) = self.gpu.table();
        let mut set = vk::DescriptorSet::default();
        // SAFETY: the description is whole, and the pool has a set left. The sets go with their pool.
        unsafe { (table.allocate_sets)(device, &info, &mut set) }.ok("vkAllocateDescriptorSets")?;
        self.left -= 1;
        Ok(set)
    }

    fn pool(&self, sets: u32) -> Result<Owned<vk::DescriptorPool>, Failed> {
        let sizes: Vec<_> = self.holds.iter().map(|size| vk::PoolSize { count: size.count * sets, ..*size }).collect();
        let info = vk::DescriptorPoolInfo {
            kind: kind::DESCRIPTOR_POOL,
            sets,
            size_count: sizes.len() as u32,
            sizes: sizes.as_ptr(),
            ..Default::default()
        };
        // SAFETY: as in `new`.
        self.gpu.own(
            "vkCreateDescriptorPool",
            |table, device, out| unsafe { (table.create_descriptor_pool)(device, &info, ptr::null(), out) },
            |table| table.destroy_descriptor_pool,
        )
    }

    /// Takes back a set that nothing draws with any more.
    pub fn give(&mut self, set: vk::DescriptorSet) {
        self.free.push(set);
    }

    /// Says that the binding `binding` of `set` is `texture`, once the GPU does not read the set.
    pub fn point(&self, set: vk::DescriptorSet, binding: u32, texture: &Texture) {
        self.gpu.settle();
        let image = vk::ImageDescriptor { view: texture.view(), layout: vk::LAYOUT_SHADER_READ, ..Default::default() };
        let write = vk::WriteSet {
            kind: kind::WRITE_SET,
            set,
            binding,
            count: 1,
            holds: vk::HOLDS_SAMPLED_IMAGE,
            images: &image,
            ..Default::default()
        };
        let (table, device) = self.gpu.table();
        // SAFETY: the description is whole, and nothing uses the set now.
        unsafe { (table.update_sets)(device, 1, &write, 0, ptr::null()) };
    }
}

#[cfg(test)]
mod tests;
