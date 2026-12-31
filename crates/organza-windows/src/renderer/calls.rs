//! What the shaders know of each draw call, and of the frame.
//!
//! A call has no constants of its own to bind: the numbers of every call lie in
//! one buffer, and the corners that a call draws say which are its own. So
//! between two calls nothing changes but what their instances need.

use std::{io, ptr};

use organza::scene::{DrawItem, NO_CLIP};
use organza_shell::blur::Blur;
use organza_shell::calls::{Mapped, device_clip, frame_numbers, mapped};

use super::gpu::{Buffer, Gpu};
use crate::sys::com::Com;
use crate::sys::d3d::{
    BIND_CONSTANT_BUFFER, BIND_SHADER_RESOURCE, BIND_VERTEX_BUFFER, ID3D11Buffer, ID3D11ShaderResourceView,
};

/// The groups of four floats that a call has: see `calls` in the shader.
const GROUPS: usize = 5;

/// The buffers of the calls, for as many as the largest plan had.
struct Room {
    calls: usize,
    numbers: Buffer,
    view: Com<ID3D11ShaderResourceView>,
    /// The index of the call times four, and the corner: four to a call.
    corners: Buffer,
}

/// The numbers of the frame and of its calls, in the GPU's memory.
pub struct Calls {
    frame: Buffer,
    /// What the buffers hold.
    frame_holds: [[f32; 4]; 2],
    /// One over the side of each atlas.
    sides: [f32; 2],
    holds: Vec<[f32; 4]>,
    /// The numbers of the next frame, kept for their memory.
    next: Vec<[f32; 4]>,
    room: Option<Room>,
}

impl Calls {
    pub fn new(gpu: &Gpu) -> io::Result<Calls> {
        let frame = gpu.dynamic_buffer(2 * size_of::<[f32; 4]>(), BIND_CONSTANT_BUFFER)?;
        let (holds, next) = (Vec::new(), Vec::new());
        Ok(Calls { frame, frame_holds: Default::default(), sides: [0.; 2], holds, next, room: None })
    }

    /// Writes what the shaders need for `plan`, drawn at `scale` on a target of `size`
    /// with atlases of the sides `atlases`, and binds it. What is there already is not written again.
    pub fn upload(
        &mut self,
        gpu: &Gpu,
        plan: &[DrawItem],
        scale: f32,
        size: (usize, usize),
        atlases: (usize, usize),
    ) -> io::Result<()> {
        self.sides = [1. / atlases.0 as f32, 1. / atlases.1 as f32];
        self.write_frame(gpu, scale, size, None)?;
        if self.room.as_ref().is_none_or(|room| room.calls < plan.len()) {
            self.holds.clear();
            self.room = Some(Room::new(gpu, plan.len().next_power_of_two().max(16))?);
        }
        let Some(room) = &self.room else { return Ok(()) };
        self.next.clear();
        self.next.extend(plan.iter().flat_map(|item| numbers(item, scale, size)));
        if self.next != self.holds {
            gpu.replace(&room.numbers, &self.next)?;
            std::mem::swap(&mut self.next, &mut self.holds);
        }
        let context = &gpu.context;
        // SAFETY: the buffers are of this device, and the context holds on to what is bound.
        unsafe {
            context.VSSetConstantBuffers(0, 1, &self.frame.as_ptr());
            context.VSSetShaderResources(0, 1, &room.view.as_ptr().cast_const());
        }
        Ok(())
    }

    /// Writes the numbers of the frame, with where the picture of `blur` lies for the call that draws it.
    pub fn write_frame(&mut self, gpu: &Gpu, scale: f32, size: (usize, usize), blur: Option<&Blur>) -> io::Result<()> {
        let frame = frame_numbers(size, scale, self.sides, blur);
        if frame != self.frame_holds {
            gpu.replace(&self.frame, &frame)?;
            self.frame_holds = frame;
        }
        Ok(())
    }

    /// The buffer of corners for the second slot of the input.
    pub fn corners(&self) -> *const ID3D11Buffer {
        self.room.as_ref().map_or(ptr::null(), |room| room.corners.as_ptr())
    }

    /// Gives back the buffers of the calls.
    pub fn trim(&mut self) {
        (self.room, self.holds, self.next) = (None, Vec::new(), Vec::new());
    }
}

impl Room {
    fn new(gpu: &Gpu, calls: usize) -> io::Result<Room> {
        let numbers = gpu.dynamic_buffer(calls * GROUPS * size_of::<[f32; 4]>(), BIND_SHADER_RESOURCE)?;
        let view = gpu.floats(&numbers)?;
        let corners: Vec<u32> = (0..4 * calls as u32).collect();
        let corners = gpu.fixed_buffer(&corners, BIND_VERTEX_BUFFER)?;
        Ok(Room { calls, numbers, view, corners })
    }
}

/// The numbers of one call. A turned call is cut by the scissor, not by its bounds.
fn numbers(item: &DrawItem, scale: f32, size: (usize, usize)) -> [[f32; 4]; GROUPS] {
    let (x, y, w, h) = device_clip(item.clip, scale, size).unwrap_or_default();
    let Mapped { place: [left, top, zoom], turn, warp } = mapped(item);
    [
        [left, top, zoom, item.opacity],
        [x as f32, y as f32, (x + w) as f32, (y + h) as f32],
        item.cut.map_or(NO_CLIP, |c| [c.x, c.y, c.right(), c.bottom()]),
        turn,
        warp,
    ]
}
