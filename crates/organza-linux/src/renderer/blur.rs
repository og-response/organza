//! What is behind a box, blurred: the two textures that the steps of [`organza_shell::blur`] read and write in turn.

use organza_shell::blur::{Blur, Sizes, Step, StepNumbers, fits, room};
use organza_shell::damage::Px;

use super::gpu::{Commands, Format, Gpu, Owned, State, Texture, Use};
use super::pipeline::{Numbers, Pipelines, framebuffer, step_pass};
use crate::sys::vulkan::{self as vk, Failed, kind};

/// The numbers of a step lie where those of a call and its frame lie: see `place_step` in the shader.
pub const STEP_NUMBERS: usize = size_of::<StepNumbers>() / size_of::<[f32; 4]>();

/// The image that is drawn into, for a copy.
#[derive(Clone, Copy)]
pub struct Source {
    pub image: vk::Image,
    /// What it is ready for between two passes.
    pub state: State,
}

/// What blurs. It holds nothing before the first page with a blur, and gives its textures back after the last.
#[derive(Default)]
pub struct Blurs {
    pass: Option<Owned<vk::RenderPass>>,
    held: Option<[Held; 2]>,
}

struct Held {
    texture: Texture,
    framebuffer: Owned<vk::Framebuffer>,
    set: vk::DescriptorSet,
    /// Whether nothing was written to it yet.
    is_new: bool,
}

impl Blurs {
    /// Makes textures that are large enough for blurs of `least`, on a target of `target` pixels, or drops them when
    /// there is no blur. Without the memory for them nothing is blurred, as an image without memory is not drawn.
    pub fn fit(
        &mut self,
        gpu: &Gpu,
        pipelines: &mut Pipelines,
        format: Format,
        least: Option<Sizes>,
        target: (usize, usize),
    ) -> Result<(), Failed> {
        let Some(least) = least else {
            self.drop_textures(pipelines);
            return Ok(());
        };
        let size = |held: &Held| (held.texture.width as u32, held.texture.height as u32);
        if self.held.as_ref().is_some_and(|held| held.iter().zip(least).all(|(held, least)| fits(size(held), least))) {
            return Ok(());
        }
        self.drop_textures(pipelines);
        if self.pass.is_none() {
            self.pass = Some(step_pass(gpu, format)?);
        }
        let pass = self.pass.as_ref().expect("the pass made above").raw();
        let mut make = |least| {
            let (width, height) = room(least, target);
            let texture = gpu.texture(width as usize, height as usize, format, Use::Both)?;
            let framebuffer = framebuffer(gpu, pass, texture.view(), (texture.width, texture.height))?;
            let set = pipelines.images.take()?;
            pipelines.images.point(set, 0, &texture);
            Ok::<_, Failed>(Held { texture, framebuffer, set, is_new: true })
        };
        self.held = match make(least[0]).map(|first| (first, make(least[1]))) {
            Ok((first, Ok(second))) => Some([first, second]),
            Ok((first, Err(_))) => {
                pipelines.images.give(first.set);
                None
            }
            Err(_) => None,
        };
        Ok(())
    }

    /// Gives back the textures.
    pub fn drop_textures(&mut self, pipelines: &mut Pipelines) {
        for held in self.held.take().into_iter().flatten() {
            pipelines.images.give(held.set);
        }
    }

    /// Whether there is what a blur needs.
    pub fn are_ready(&self) -> bool {
        self.held.is_some()
    }

    /// What binds the blurred picture of `blur`.
    pub fn picture(&self, blur: &Blur) -> Option<vk::DescriptorSet> {
        Some(self.held.as_ref()?[blur.result()].set)
    }

    /// Blurs the region of `blur` in `from`, between two passes. The first group of sets has to be bound. It
    /// changes the pipeline, the second group, the numbers, the viewport and the scissor.
    pub fn run(
        &mut self,
        commands: &Commands<'_>,
        pipelines: &mut Pipelines,
        from: Source,
        blur: &Blur,
    ) -> Result<(), Failed> {
        let (Some(held), Some(pass)) = (&mut self.held, &self.pass) else { return Ok(()) };
        let first = &mut held[0];
        let (x, y, w, h) = blur.region;
        let before = if std::mem::take(&mut first.is_new) { State::New } else { State::Read };
        commands.change(&first.texture, before, State::Written);
        commands.change_image(from.image, from.state, State::Source);
        commands.copy_part(from.image, (x, y), &first.texture, (w, h));
        commands.change_image(from.image, State::Source, from.state);
        commands.change(&first.texture, State::Written, State::Read);

        let pipeline = pipelines.step(pass.raw())?;
        let (table, raw) = commands.raw();
        // SAFETY: no pass is under way, and the pipeline goes with those that follow.
        unsafe { (table.bind_pipeline)(raw, vk::GRAPHICS, pipeline) };
        for (index, step) in blur.steps().iter().enumerate() {
            let (read, written) = (index % 2, (index + 1) % 2);
            held[written].is_new = false;
            run_step(commands, pipelines, pass.raw(), held[read].set, &held[written], step);
        }
        Ok(())
    }
}

fn run_step(
    commands: &Commands<'_>,
    pipelines: &Pipelines,
    pass: vk::RenderPass,
    from: vk::DescriptorSet,
    to: &Held,
    step: &Step,
) {
    let rect: Px = (0, 0, step.to.0, step.to.1);
    let area = vk::Rect { x: 0, y: 0, width: rect.2, height: rect.3 };
    let framebuffer = to.framebuffer.raw();
    let begin = vk::PassBegin { kind: kind::PASS_BEGIN, pass, framebuffer, area, ..Default::default() };
    let viewport = vk::Viewport { width: rect.2 as f32, height: rect.3 as f32, far: 1., ..Default::default() };
    let numbers: &Numbers<STEP_NUMBERS> = &step.numbers;
    let (table, raw) = commands.raw();
    // SAFETY: the framebuffer goes with the pass, the set with its group, and the numbers lie in the range of the
    // layout. One set, one viewport and one rectangle are given, and three corners that need no buffer.
    unsafe {
        let layout = pipelines.layout();
        (table.begin_pass)(raw, &begin, 0);
        (table.set_viewport)(raw, 0, 1, &viewport);
        (table.set_scissor)(raw, 0, 1, &area);
        (table.bind_sets)(raw, vk::GRAPHICS, layout, 1, 1, &from, 0, std::ptr::null());
        let size = size_of_val(numbers) as u32;
        (table.push_constants)(raw, layout, vk::SHADER_VERTEX, 0, size, numbers.as_ptr().cast());
        (table.draw)(raw, 3, 1, 0, 0);
        (table.end_pass)(raw);
    }
}
