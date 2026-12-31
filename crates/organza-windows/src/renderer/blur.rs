//! What is behind a box, blurred: the two textures that the steps of [`organza_shell::blur`] read and write in turn.

use std::{io, ptr};

use organza_shell::blur::{Blur, Sizes, StepNumbers, fits, room};

use super::gpu::{Buffer, Format, Gpu, Texture};
use super::painter::to_rect;
use super::pipeline::STEP;
use crate::sys::com::Com;
use crate::sys::d3d::{
    BIND_CONSTANT_BUFFER, BIND_RENDER_TARGET, BIND_SHADER_RESOURCE, ID3D11PixelShader, ID3D11RenderTargetView,
    ID3D11ShaderResourceView, ID3D11VertexShader, Viewport,
};

/// What blurs. It holds nothing before the first page with a blur, and gives its textures back after the last.
#[derive(Default)]
pub struct Blurs {
    shaders: Option<Shaders>,
    held: Option<[Held; 2]>,
}

struct Shaders {
    vertex: Com<ID3D11VertexShader>,
    pixel: Com<ID3D11PixelShader>,
    /// The numbers of the step that is drawn: see `Step` in the shader.
    numbers: Buffer,
}

struct Held {
    texture: Texture,
    view: Com<ID3D11ShaderResourceView>,
    target: Com<ID3D11RenderTargetView>,
}

impl Blurs {
    /// Makes textures that are large enough for blurs of `least`, on a target of `target` pixels, or drops them when
    /// there is no blur. Without the memory for them nothing is blurred, as an image without memory is not drawn.
    pub fn fit(&mut self, gpu: &Gpu, least: Option<Sizes>, target: (usize, usize)) -> io::Result<()> {
        let Some(least) = least else {
            self.held = None;
            return Ok(());
        };
        let size = |held: &Held| (held.texture.width as u32, held.texture.height as u32);
        if self.held.as_ref().is_some_and(|held| held.iter().zip(least).all(|(held, least)| fits(size(held), least))) {
            return Ok(());
        }
        self.held = None;
        if self.shaders.is_none() {
            self.shaders = Some(Shaders::new(gpu)?);
        }
        let make = |least| {
            let (width, height) = room(least, target);
            let bind = BIND_SHADER_RESOURCE | BIND_RENDER_TARGET;
            let texture = gpu.texture(width as usize, height as usize, Format::Bgra, bind)?;
            Ok::<_, io::Error>(Held { view: gpu.view(&texture)?, target: gpu.target(&texture)?, texture })
        };
        self.held = make(least[0]).and_then(|first| Ok([first, make(least[1])?])).ok();
        Ok(())
    }

    /// Drops the textures.
    pub fn clear(&mut self) {
        self.held = None;
    }

    /// Whether there is what a blur needs.
    #[cfg(test)]
    pub fn are_ready(&self) -> bool {
        self.held.is_some()
    }

    /// The blurred picture of `blur`, as a shader reads it.
    pub fn picture(&self, blur: &Blur) -> Option<&Com<ID3D11ShaderResourceView>> {
        Some(&self.held.as_ref()?[blur.result()].view)
    }

    /// Blurs the region of `blur` in `from`. Afterwards the context has other states, shaders and targets than before.
    /// `false` when there is not what it needs, and then nothing is done.
    pub fn run(&self, gpu: &Gpu, from: &Texture, blur: &Blur) -> io::Result<bool> {
        let (Some(held), Some(shaders)) = (&self.held, &self.shaders) else { return Ok(false) };
        let [x, y, w, h] = [blur.region.0, blur.region.1, blur.region.2, blur.region.3].map(|v| v as usize);
        gpu.copy(from, [x, y, w, h], &held[0].texture, [0, 0]);
        let context = &gpu.context;
        // SAFETY: the shaders and the buffer are of this device. The corners come from their number, so no input
        // is bound, and with no state for the blending the pixels are replaced.
        unsafe {
            context.IASetInputLayout(ptr::null());
            context.OMSetBlendState(ptr::null(), ptr::null(), u32::MAX);
            context.VSSetShader(shaders.vertex.as_ptr(), ptr::null(), 0);
            context.PSSetShader(shaders.pixel.as_ptr(), ptr::null(), 0);
            context.VSSetConstantBuffers(1, 1, &shaders.numbers.as_ptr());
        }
        for (index, step) in blur.steps().iter().enumerate() {
            let (read, written) = (&held[index % 2], &held[(index + 1) % 2]);
            gpu.replace(&shaders.numbers, &step.numbers)?;
            let (width, height) = step.to;
            let viewport = Viewport { width: width as f32, height: height as f32, max_depth: 1., ..Default::default() };
            // SAFETY: one view, one viewport and one rectangle are given, all of this device. What is written is
            // not read at the same time: the view of the step before is unbound first.
            unsafe {
                context.PSSetShaderResources(2, 1, &ptr::null());
                context.OMSetRenderTargets(1, &written.target.as_ptr().cast_const(), ptr::null());
                context.PSSetShaderResources(2, 1, &read.view.as_ptr().cast_const());
                context.RSSetViewports(1, &viewport);
                context.RSSetScissorRects(1, &to_rect((0, 0, width, height)));
                context.Draw(3, 0);
            }
        }
        Ok(true)
    }
}

impl Shaders {
    fn new(gpu: &Gpu) -> io::Result<Shaders> {
        let [vertex, pixel] = &STEP;
        let numbers = gpu.dynamic_buffer(size_of::<StepNumbers>(), BIND_CONSTANT_BUFFER)?;
        Ok(Shaders { vertex: gpu.vertex_shader(vertex.code)?, pixel: gpu.pixel_shader(pixel.code)?, numbers })
    }
}
