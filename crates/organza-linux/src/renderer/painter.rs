//! Draws a plan into a target: everything of a device that a frame needs.

use std::io;

use organza::{Color, Ui};
use organza_shell::atlas::{Atlas, SharedAtlas};
use organza_shell::blur::{self, Blur};
use organza_shell::calls::{self, CallNumbers, clamp_range, device_clip, frame_numbers, meet, numbers};
use organza_shell::damage::Px;
use organza_shell::floor::{Floor, Floors};
use organza_shell::layers::{INSTANCE_SIZE, Layers};
use organza_shell::partial::Damage;

use super::blur::{Blurs, Source};
use super::gpu::{Buffer, Commands, Format, Gpu, Order, Owned, State, Texture, Use};
use super::pictures::Pictures;
#[cfg(test)]
use super::pipeline::EVERYTHING;
use super::pipeline::{CALL_NUMBERS, FRAME_NUMBERS, IMAGES, Numbers, Passes, Pipelines, TURNED, shader_for};
use crate::sys::vulkan::{self as vk, Failed, kind};

/// A texture that pages are drawn into.
pub struct Sheet {
    framebuffer: Owned<vk::Framebuffer>,
    pub texture: Texture,
}

/// What is drawn into.
pub struct Target<'a> {
    pub picture: Picture<'a>,
    /// The colour below the page.
    pub clear: Color,
    /// What to draw over what the target holds. `None`: every pixel.
    pub damage: Option<Damage<'a>>,
}

/// The pixels of a target.
#[derive(Clone, Copy)]
pub enum Picture<'a> {
    Sheet(&'a Sheet),
    /// A picture of a window, which is taken and shown in an order.
    Shown {
        framebuffer: vk::Framebuffer,
        /// `None` when the window does not let it be read: then nothing is blurred.
        image: Option<vk::Image>,
        passes: &'a Passes,
        size: (usize, usize),
        order: Order,
    },
}

impl Picture<'_> {
    fn size(&self) -> (usize, usize) {
        match self {
            Picture::Sheet(sheet) => (sheet.texture.width, sheet.texture.height),
            Picture::Shown { size, .. } => *size,
        }
    }

    /// What a blur copies from.
    fn source(&self) -> Option<Source> {
        match self {
            Picture::Sheet(sheet) => Some(Source { image: sheet.texture.image(), state: State::Source }),
            Picture::Shown { image, .. } => image.map(|image| Source { image, state: State::Shown }),
        }
    }

    fn order(&self) -> Order {
        if let Picture::Shown { order, .. } = self { *order } else { Order::default() }
    }
}

/// What draws on one device. It is made anew when the device is lost.
pub struct Painter {
    pub layers: Layers<Buffer>,
    pub pictures: Pictures,
    pub blurs: Blurs,
    floors: Floors,
    /// The memory for the parts of a frame, each with its floor.
    parts: Vec<(Px, Option<Floor>)>,
    pipelines: Pipelines,
    /// The format of what is drawn into.
    pub format: Format,
    pub gpu: Gpu,
    /// Whether the CPU shades the pixels, for which there are narrow shaders.
    pub is_software: bool,
    #[cfg(test)]
    pub shortcuts: Shortcuts,
    #[cfg(test)]
    pub partial_frames: usize,
}

/// What is bound, so that a draw call binds only what is new.
#[derive(Default)]
struct Bound {
    pipeline: Option<vk::Pipeline>,
    image: Option<vk::DescriptorSet>,
    scissor: Option<Px>,
    numbers: Option<CallNumbers>,
}

impl Painter {
    /// What draws into pictures of `format` on `gpu`.
    pub fn new(gpu: Gpu, format: Format) -> io::Result<Painter> {
        let mut pipelines = Pipelines::new(&gpu, format)?;
        let pictures = Pictures::new(&gpu, &mut pipelines)?;
        Ok(Painter {
            layers: Layers::default(),
            pictures,
            blurs: Blurs::default(),
            floors: Floors::default(),
            parts: Vec::new(),
            pipelines,
            format,
            is_software: gpu.is_software(),
            gpu,
            #[cfg(test)]
            shortcuts: Shortcuts::default(),
            #[cfg(test)]
            partial_frames: 0,
        })
    }

    /// A texture of `size` pixels to draw into.
    pub fn sheet(&self, size: (usize, usize)) -> io::Result<Sheet> {
        self.gpu.check_size(size)?;
        let texture = self.gpu.texture(size.0, size.1, self.format, Use::Drawn)?;
        Ok(Sheet { framebuffer: self.pipelines.passes.framebuffer(&self.gpu, texture.view(), size)?, texture })
    }

    /// Draws the plan of `ui`, whose letters and emoji are in `atlases`. The GPU still draws when this returns.
    pub fn draw(&mut self, ui: &Ui, atlases: [&SharedAtlas; 2], target: &Target<'_>) -> io::Result<()> {
        #[cfg(test)]
        {
            self.partial_frames += usize::from(target.damage.is_some());
        }
        let order = target.picture.order();
        if order.before.is_none() && target.damage.is_some_and(|damage| damage.rects.is_empty()) {
            return Ok(());
        }
        self.gpu.finish()?;
        self.layers.upload(ui, |count| self.gpu.instances(count * INSTANCE_SIZE))?;
        let [mut mask, mut colour] = atlases.map(|atlas| atlas.borrow_mut());
        self.pictures.prepare(&self.gpu, &mut self.pipelines, ui, [&mask, &colour])?;
        let size = target.picture.size();
        let least = target.picture.source().and_then(|_| blur::sizes(ui.plan(), ui.scale(), size));
        self.blurs.fit(&self.gpu, &mut self.pipelines, self.format, least, size)?;
        let gpu = self.gpu.clone();
        gpu.submit(order, |commands| {
            self.pictures.copy(commands, [&mask, &colour]);
            self.pass(commands, ui, [&mask, &colour], target)
        })?;
        mask.written();
        colour.written();
        Ok(())
    }

    /// Records the pass that draws the plan.
    fn pass(
        &mut self,
        commands: &Commands<'_>,
        ui: &Ui,
        atlases: [&Atlas; 2],
        target: &Target<'_>,
    ) -> Result<(), Failed> {
        let (plan, scale) = (ui.plan(), ui.scale());
        let size = target.picture.size();
        // The background of a page usually covers the whole target first: the clear
        // takes its colour, and the quad is not drawn, so no pixel is shaded twice.
        let backdrop = ui.backdrop(size.0, size.1);
        #[cfg(test)]
        let backdrop = backdrop.filter(|_| self.shortcuts.backdrop);
        let below = calls::below(target.clear, backdrop);
        self.begin(commands, target, size, target.damage.is_none().then_some(below));
        let sides = atlases.map(|atlas| 1. / atlas.size() as f32);
        self.push::<FRAME_NUMBERS>(commands, CALL_NUMBERS, &frame_numbers(size, scale, sides, None));
        self.bind_sets(commands, 0, &self.pictures.sets());
        if let Some(instances) = self.layers.buffer() {
            commands.bind_instances(instances);
        }

        let whole = [(0, 0, size.0 as u32, size.1 as u32)];
        let mut bound = Bound::default();
        let source = target.picture.source().filter(|_| self.blurs.are_ready());
        let mut blurred = None;
        self.floors.find(ui, size);
        #[cfg(test)]
        if !self.shortcuts.floor {
            self.floors = Floors::default();
        }
        let mut parts = std::mem::take(&mut self.parts);
        parts.clear();
        // A blur reads what other parts have drawn.
        let cuts = self.is_software && !blur::any(plan);
        for &rect in target.damage.map_or(&whole[..], |damage| damage.rects) {
            self.floors.cut(rect, cuts, &mut parts);
        }
        for &(rect, floor) in &parts {
            // What lies under an opaque box is not drawn, and the clear draws the box.
            let ground = calls::below(target.clear, floor.map(|floor| floor.colour).or(backdrop));
            if target.damage.is_some() || ground != below {
                // Right before the rectangle is drawn: another may have drawn a part of it already.
                clear(commands, rect, ground);
            }
            for (index, item) in plan.iter().enumerate().skip(floor.map_or(0, |floor| floor.item)) {
                let Some(bounds) = device_clip(item.clip, scale, size) else { continue };
                let Some(clip) = meet(bounds, rect) else { continue };
                if item.blur.is_some() {
                    let Some(source) = source else { continue };
                    if let Some(blur) = Blur::of(item, scale, size) {
                        end(commands);
                        self.blurs.run(commands, &mut self.pipelines, source, &blur)?;
                        self.begin(commands, target, size, None);
                        // The call that draws the picture comes next. No other reads where it lies.
                        let frame = frame_numbers(size, scale, sides, Some(&blur));
                        self.push::<FRAME_NUMBERS>(commands, CALL_NUMBERS, &frame);
                        (bound, blurred) = (Bound::default(), self.blurs.picture(&blur));
                        continue;
                    }
                }
                let layer = self.layers.get(item.layer);
                let count = ui.layer_instances(item.layer).0.len() as u32;
                let Some((mut start, mut len)) = clamp_range(item.start, item.len, count) else { continue };
                if index == 0 && backdrop.is_some() {
                    (start, len) = (start + 1, len - 1);
                }
                if let Some(floor) = floor {
                    (start, len) = floor.over(index, (start, len));
                }
                if let Some(damage) = target.damage {
                    let reach = damage.reach(item, scale, clip, (start, start + len));
                    (start, len) = reach.map_or((start, 0), |(from, to)| (from, to - from));
                }
                if len == 0 {
                    continue;
                }
                let turned = item.is_turned();
                let is_picture = item.image.is_some() || item.blur.is_some();
                if is_picture {
                    let set = item.image.map_or(blurred, |id| self.pictures.image(id));
                    let Some(set) = set else { continue };
                    if bound.image.replace(set) != Some(set) {
                        self.bind_sets(commands, 1, &[set]);
                    }
                }
                let pipeline = if let Some(shader) = item.shader {
                    // The two halves of its box are one instance.
                    len = 1;
                    let Some(pipeline) = self.pipelines.fill(shader, turned)? else { continue };
                    pipeline
                } else {
                    let kinds = if is_picture { IMAGES } else { layer.kinds & !IMAGES };
                    let shader = if turned { TURNED } else { shader_for(self.is_software, kinds) };
                    #[cfg(test)]
                    let shader = if self.shortcuts.shader || turned { shader } else { EVERYTHING };
                    self.pipelines.get(shader)?
                };
                if bound.pipeline.replace(pipeline) != Some(pipeline) {
                    let (table, raw) = commands.raw();
                    // SAFETY: the pipeline goes with the pass that is under way.
                    unsafe { (table.bind_pipeline)(raw, vk::GRAPHICS, pipeline) };
                }
                // The vertex shader cuts what lies along the pixels to its call.
                let scissor = if turned { clip } else { rect };
                if bound.scissor.replace(scissor) != Some(scissor) {
                    let (table, raw) = commands.raw();
                    // SAFETY: one rectangle is given.
                    unsafe { (table.set_scissor)(raw, 0, 1, &to_rect(scissor)) };
                }
                let numbers = numbers(item, bounds);
                if bound.numbers.replace(numbers) != Some(numbers) {
                    self.push(commands, 0, &numbers);
                }
                let (table, raw) = commands.raw();
                // SAFETY: the instances are in the bound buffer, where their layer starts.
                unsafe { (table.draw)(raw, 4, len, 0, layer.start + start) };
            }
        }
        end(commands);
        self.parts = parts;
        Ok(())
    }

    /// Begins a pass, after a clear to the colour `below` or over what the target holds.
    fn begin(&self, commands: &Commands<'_>, target: &Target<'_>, size: (usize, usize), below: Option<[f32; 4]>) {
        let (passes, framebuffer) = match target.picture {
            Picture::Sheet(sheet) => (&self.pipelines.passes, sheet.framebuffer.raw()),
            Picture::Shown { framebuffer, passes, .. } => (passes, framebuffer),
        };
        let pass = if below.is_some() { &passes.clear } else { &passes.keep };
        let clear = below.unwrap_or_default();
        let begin = vk::PassBegin {
            kind: kind::PASS_BEGIN,
            pass: pass.raw(),
            framebuffer,
            area: vk::Rect { x: 0, y: 0, width: size.0 as u32, height: size.1 as u32 },
            clear_count: 1,
            clears: &clear,
            ..Default::default()
        };
        let viewport = vk::Viewport { width: size.0 as f32, height: size.1 as f32, far: 1., ..Default::default() };
        let (table, raw) = commands.raw();
        // SAFETY: the framebuffer goes with both passes, and one viewport is given.
        unsafe {
            (table.begin_pass)(raw, &begin, 0);
            (table.set_viewport)(raw, 0, 1, &viewport);
        }
    }

    /// Gives the shaders `numbers`, of which the first is the number `at` of `Call`.
    fn push<const N: usize>(&self, commands: &Commands<'_>, at: usize, numbers: &Numbers<N>) {
        const { assert!(N == CALL_NUMBERS || N == FRAME_NUMBERS) };
        let (table, raw) = commands.raw();
        let (offset, size) = (at * size_of::<[f32; 4]>(), size_of_val(numbers));
        // SAFETY: the numbers lie in the range of the layout, which is that of a call and its frame.
        unsafe {
            let layout = self.pipelines.layout();
            (table.push_constants)(raw, layout, vk::SHADER_VERTEX, offset as u32, size as u32, numbers.as_ptr().cast());
        }
    }

    /// Binds `sets` from the group `first` of the shader on.
    fn bind_sets(&self, commands: &Commands<'_>, first: u32, sets: &[vk::DescriptorSet]) {
        let (table, raw) = commands.raw();
        let (layout, count) = (self.pipelines.layout(), sets.len() as u32);
        // SAFETY: the sets are as many as said, and of the layouts that the groups have.
        unsafe { (table.bind_sets)(raw, vk::GRAPHICS, layout, first, count, sets.as_ptr(), 0, std::ptr::null()) };
    }

    /// Gives back the instances and what the CPU writes pixels into, and with `all` the images.
    pub fn trim(&mut self, all: bool) {
        self.gpu.settle();
        self.layers.clear();
        self.blurs.drop_textures(&mut self.pipelines);
        self.pictures.trim(&mut self.pipelines, all);
    }
}

/// Ends the pass that is under way.
fn end(commands: &Commands<'_>) {
    let (table, raw) = commands.raw();
    // SAFETY: a pass was begun.
    unsafe { (table.end_pass)(raw) };
}

/// Fills a rectangle of the target with one colour.
fn clear(commands: &Commands<'_>, rect: Px, colour: [f32; 4]) {
    let what = vk::ClearAttachment { aspect: vk::ASPECT_COLOUR, index: 0, colour };
    let place = vk::ClearRect { rect: to_rect(rect), layer: 0, layers: 1 };
    let (table, raw) = commands.raw();
    // SAFETY: a pass is under way, and one colour and one rectangle inside of it are given.
    unsafe { (table.clear_attachments)(raw, 1, &what, 1, &place) };
}

fn to_rect((x, y, width, height): Px) -> vk::Rect {
    vk::Rect { x: x as i32, y: y as i32, width, height }
}

/// The shortcuts that must not change a pixel, each of which a test can turn off.
#[cfg(test)]
#[derive(Clone, Copy, Debug)]
pub struct Shortcuts {
    /// The page's background becomes the clear.
    pub backdrop: bool,
    /// Each call is drawn by the shader with the fewest kinds.
    pub shader: bool,
    /// A part of a frame is drawn from the uppermost box that all of it lies in.
    pub floor: bool,
}

#[cfg(test)]
impl Default for Shortcuts {
    fn default() -> Shortcuts {
        Shortcuts { backdrop: true, shader: true, floor: true }
    }
}
