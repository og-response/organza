//! Draws a plan into a target: everything of a device that a frame needs.

use std::io;

use organza::{Color, Ui};
use organza_shell::blur::{self, Blur};
use organza_shell::calls::{clamp_range, device_clip, meet};
use organza_shell::damage::Px;
use organza_shell::floor::{Floor, Floors};
use organza_shell::partial::Damage;

use super::blur::Blurs;
use super::calls::Calls;
use super::gpu::{Gpu, Texture};
use super::layers::{INSTANCE_SIZE, Images, Layers};
#[cfg(test)]
use super::pipeline::EVERYTHING;
use super::pipeline::{FillWith, IMAGES, Pipelines, TURNED};
use crate::atlas::SharedAtlas;
use crate::sys::com::Com;
use crate::sys::d3d::{
    ID3D11Buffer, ID3D11DeviceContext1, ID3D11InputLayout, ID3D11PixelShader, ID3D11RenderTargetView,
    ID3D11ShaderResourceView, ID3D11VertexShader, Rect, Viewport,
};

/// What is drawn into.
pub struct Target<'a> {
    pub view: &'a Com<ID3D11RenderTargetView>,
    /// What the view is of.
    pub texture: &'a Texture,
    pub size: (usize, usize),
    /// The colour below the page.
    pub clear: Color,
    /// What to draw over what the target holds. `None`: every pixel.
    pub damage: Option<Damage<'a>>,
}

/// What draws on one device. It is made anew when the device is lost.
pub struct Painter {
    pub gpu: Gpu,
    /// The context as what clears rectangles.
    clears: Com<ID3D11DeviceContext1>,
    pipelines: Pipelines,
    calls: Calls,
    pub layers: Layers,
    pub images: Images,
    pub blurs: Blurs,
    floors: Floors,
    /// The memory for the parts of a frame, each with its floor.
    parts: Vec<(Px, Option<Floor>)>,
    #[cfg(test)]
    pub shortcuts: Shortcuts,
    #[cfg(test)]
    pub partial_frames: usize,
}

/// What is bound to the context, so that a draw call binds only what is new.
#[derive(Default)]
struct Bound {
    vertex: Option<*mut ID3D11VertexShader>,
    pixel: Option<*mut ID3D11PixelShader>,
    /// The fields of an instance. `None`: those that every frame begins with.
    layout: Option<*mut ID3D11InputLayout>,
    layer: Option<u32>,
    /// The layer whose instances are bound once more, from the second on.
    halves: Option<u32>,
    picture: Option<*const ID3D11ShaderResourceView>,
    scissor: Option<Px>,
}

impl Painter {
    pub fn new(gpu: Gpu) -> io::Result<Painter> {
        let clears = gpu.context.cast()?;
        let pipelines = Pipelines::new(&gpu)?;
        let calls = Calls::new(&gpu)?;
        Ok(Painter {
            gpu,
            clears,
            pipelines,
            calls,
            layers: Layers::default(),
            images: Images::default(),
            blurs: Blurs::default(),
            floors: Floors::default(),
            parts: Vec::new(),
            #[cfg(test)]
            shortcuts: Shortcuts::default(),
            #[cfg(test)]
            partial_frames: 0,
        })
    }

    /// Draws the plan of `ui`, whose letters and emoji are in `atlases`. Returns the colour below the page.
    pub fn draw(&mut self, ui: &Ui, atlases: [&SharedAtlas; 2], target: &Target<'_>) -> io::Result<[f32; 4]> {
        let (plan, scale, size) = (ui.plan(), ui.scale(), target.size);
        self.layers.sweep(ui);
        self.images.sweep(ui);
        for item in plan {
            self.layers.upload(&self.gpu, ui, item.layer)?;
            if let Some(id) = item.image {
                self.images.upload(&self.gpu, ui, id);
            }
        }
        self.blurs.fit(&self.gpu, blur::sizes(plan, scale, size), size)?;
        for atlas in atlases {
            atlas.borrow_mut().settle(&self.gpu);
        }
        let sides = atlases.map(|atlas| atlas.borrow().size());
        self.calls.upload(&self.gpu, plan, scale, size, (sides[0], sides[1]))?;
        self.bind_frame(atlases, target);

        // The background of a page usually covers the whole target first: the clear
        // takes its colour, and the quad is not drawn, so no pixel is shaded twice.
        let backdrop = ui.backdrop(size.0, size.1);
        #[cfg(test)]
        let backdrop = backdrop.filter(|_| self.shortcuts.backdrop);
        let below = Painter::below(target.clear, backdrop);
        if target.damage.is_none() {
            self.gpu.clear(target.view, below);
        }
        #[cfg(test)]
        {
            self.partial_frames += usize::from(target.damage.is_some());
        }

        let whole = [(0, 0, size.0 as u32, size.1 as u32)];
        let mut bound = Bound::default();
        let mut blurred = None;
        self.floors.find(ui, size);
        #[cfg(test)]
        if !self.shortcuts.floor {
            self.floors = Floors::default();
        }
        let mut parts = std::mem::take(&mut self.parts);
        parts.clear();
        // A blur reads what other parts have drawn.
        let cuts = self.gpu.software && !blur::any(plan);
        for &rect in target.damage.map_or(&whole[..], |damage| damage.rects) {
            self.floors.cut(rect, cuts, &mut parts);
        }
        for &(rect, floor) in &parts {
            // What lies under an opaque box is not drawn, and the clear draws the box.
            let ground = Painter::below(target.clear, floor.map(|floor| floor.colour).or(backdrop));
            if target.damage.is_some() || ground != below {
                // Right before the rectangle is drawn: another may have drawn a part of it already.
                // SAFETY: the view is of this device, and one rectangle is given.
                unsafe { self.clears.ClearView(&raw const ***target.view, &ground, &to_rect(rect), 1) };
            }
            for (index, item) in plan.iter().enumerate().skip(floor.map_or(0, |floor| floor.item)) {
                let Some(clip) = device_clip(item.clip, scale, size).and_then(|clip| meet(clip, rect)) else {
                    continue;
                };
                if let Some(blur) = Blur::of(item, scale, size) {
                    blurred = self.blurs.run(&self.gpu, target.texture, &blur)?.then_some(blur);
                    if blurred.is_some() {
                        self.pipelines.bind_states(&self.gpu);
                        self.bind_frame(atlases, target);
                        // The call that draws the picture comes next. No other reads where it lies.
                        self.calls.write_frame(&self.gpu, scale, size, blurred.as_ref())?;
                        // The last step has left one of its textures there.
                        bound = Bound { picture: Some(std::ptr::null()), ..Bound::default() };
                    }
                    continue;
                }
                let layer = self.layers.get(item.layer);
                let Some(buffer) = &layer.buffer else { continue };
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
                let kinds = if is_picture { IMAGES } else { layer.kinds & !IMAGES };
                let pixel = if turned { TURNED } else { self.pipelines.shader_for(kinds) };
                #[cfg(test)]
                let pixel = if self.shortcuts.shader || turned { pixel } else { EVERYTHING };
                let with = if let Some(shader) = item.shader {
                    // The two halves of its box are one instance.
                    len = 1;
                    let Some(with) = self.pipelines.fill(&self.gpu, shader, turned)? else { continue };
                    if bound.halves.replace(item.layer) != Some(item.layer) {
                        let (stride, second) = (INSTANCE_SIZE as u32, INSTANCE_SIZE as u32);
                        // SAFETY: a buffer of this device with its stride and offset, and the context holds on to it.
                        unsafe { self.gpu.context.IASetVertexBuffers(2, 1, &buffer.as_ptr(), &stride, &second) };
                    }
                    with
                } else {
                    let vertex = self.pipelines.vertex[usize::from(turned)].as_ptr();
                    let pixel = self.pipelines.pixel[pixel].as_ptr();
                    FillWith { vertex, pixel, layout: self.pipelines.layout() }
                };
                if bound.layout.replace(with.layout).unwrap_or(self.pipelines.layout()) != with.layout {
                    // SAFETY: the fields are of this device, and the context holds on to them.
                    unsafe { self.gpu.context.IASetInputLayout(with.layout) };
                }
                if is_picture {
                    let blur = || blurred.as_ref().and_then(|blur| self.blurs.picture(blur));
                    let view = item.image.map_or_else(blur, |id| self.images.get(id));
                    let Some(view) = view.map(|view| view.as_ptr().cast_const()) else { continue };
                    if bound.picture.replace(view) != Some(view) {
                        // SAFETY: the view is of this device, and the context holds on to it.
                        unsafe { self.gpu.context.PSSetShaderResources(2, 1, &view) };
                    }
                }
                if bound.pixel.replace(with.pixel) != Some(with.pixel) {
                    // SAFETY: as above, with no classes to link.
                    unsafe { self.gpu.context.PSSetShader(with.pixel, std::ptr::null(), 0) };
                }
                if bound.vertex.replace(with.vertex) != Some(with.vertex) {
                    // SAFETY: as above.
                    unsafe { self.gpu.context.VSSetShader(with.vertex, std::ptr::null(), 0) };
                }
                if bound.layer.replace(item.layer) != Some(item.layer) {
                    self.bind_instances(buffer.as_ptr());
                }
                // The vertex shader cuts what lies along the pixels to its call.
                let scissor = if turned { clip } else { rect };
                if bound.scissor.replace(scissor) != Some(scissor) {
                    // SAFETY: one rectangle is given.
                    unsafe { self.gpu.context.RSSetScissorRects(1, &to_rect(scissor)) };
                }
                // SAFETY: the instances are in the bound buffer, and the corners of `plan.len()` calls in the other.
                unsafe { self.gpu.context.DrawInstanced(4, len, 4 * index as u32, start) };
            }
        }
        if bound.layout.is_some_and(|layout| layout != self.pipelines.layout()) {
            // The next frame begins with the fields of the others.
            // SAFETY: the fields are of this device, and the context holds on to them.
            unsafe { self.gpu.context.IASetInputLayout(self.pipelines.layout()) };
        }
        self.unbind(bound.picture.is_some());
        self.parts = parts;
        Ok(below)
    }

    /// Unbinds the target, and the last image if there was one: the context would hold on to them
    /// when they are dropped before the next frame.
    fn unbind(&self, image: bool) {
        // SAFETY: no target is given, and one view that is null.
        unsafe {
            self.gpu.context.OMSetRenderTargets(0, std::ptr::null(), std::ptr::null());
            if image {
                self.gpu.context.PSSetShaderResources(2, 1, &std::ptr::null());
            }
        }
    }

    /// Binds what every call of a frame shares.
    fn bind_frame(&self, atlases: [&SharedAtlas; 2], target: &Target<'_>) {
        let views = atlases.map(|atlas| atlas.borrow().view().map_or(std::ptr::null(), |v| v.as_ptr().cast_const()));
        let viewport =
            Viewport { width: target.size.0 as f32, height: target.size.1 as f32, max_depth: 1., ..Default::default() };
        // SAFETY: the views are of this device, and the context holds on to
        // them. An atlas with no texture reads as empty.
        unsafe {
            self.gpu.context.OMSetRenderTargets(1, &target.view.as_ptr().cast_const(), std::ptr::null());
            self.gpu.context.RSSetViewports(1, &viewport);
            self.gpu.context.PSSetShaderResources(0, 2, views.as_ptr());
        }
    }

    /// The colour below the page: that of `backdrop`, or the target's.
    fn below(clear: Color, backdrop: Option<u32>) -> [f32; 4] {
        backdrop.map_or([clear.r, clear.g, clear.b, clear.a], |c| {
            let channel = |shift: u32| ((c >> shift) & 0xff) as f32 / 255.;
            [channel(0), channel(8), channel(16), 1.]
        })
    }

    /// Binds the instances of a layer, and the corners of the calls.
    fn bind_instances(&self, instances: *const ID3D11Buffer) {
        let (buffers, strides) = ([instances, self.calls.corners()], [INSTANCE_SIZE as u32, 4]);
        // SAFETY: two buffers of this device, two strides and two offsets, and the context holds on to the buffers.
        unsafe { self.gpu.context.IASetVertexBuffers(0, 2, buffers.as_ptr(), strides.as_ptr(), [0; 2].as_ptr()) };
    }

    /// Gives back the buffers of the layers, and with `all` the images and the numbers of the calls.
    pub fn trim(&mut self, all: bool) {
        self.layers.clear();
        self.blurs.clear();
        if all {
            self.images.clear();
            self.calls.trim();
        }
        // The context holds on to what is bound: the next frame binds all of it again.
        // SAFETY: the call takes nothing.
        unsafe { self.gpu.context.ClearState() };
        self.pipelines.bind_states(&self.gpu);
        self.gpu.trim();
    }
}

pub fn to_rect((x, y, w, h): Px) -> Rect {
    Rect { left: x as i32, top: y as i32, right: (x + w) as i32, bottom: (y + h) as i32 }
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
