//! What the shaders know of each draw call, and of the frame.
//!
//! A call has no constants of its own to bind: the numbers of every call lie in
//! one buffer, and the corners that a call draws say which are its own. So
//! between two calls nothing changes but what their instances need.

use std::{io, ptr};

use organza::Rect;
use organza::scene::{DrawItem, NO_CLIP};

use super::gpu::{Buffer, Gpu};
use crate::sys::com::Com;
use crate::sys::d3d::{
    BIND_CONSTANT_BUFFER, BIND_SHADER_RESOURCE, BIND_VERTEX_BUFFER, ID3D11Buffer, ID3D11ShaderResourceView,
};

/// The groups of four floats that a call has: see `calls` in the shader.
const GROUPS: usize = 4;

/// Device pixels of the target: x, y, width, height.
pub type Px = (u32, u32, u32, u32);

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
    holds: Vec<[f32; 4]>,
    /// The numbers of the next frame, kept for their memory.
    next: Vec<[f32; 4]>,
    room: Option<Room>,
}

impl Calls {
    pub fn new(gpu: &Gpu) -> io::Result<Calls> {
        let frame = gpu.dynamic_buffer(2 * size_of::<[f32; 4]>(), BIND_CONSTANT_BUFFER)?;
        Ok(Calls { frame, frame_holds: Default::default(), holds: Vec::new(), next: Vec::new(), room: None })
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
        let frame = [[size.0 as f32, size.1 as f32, scale, 0.], [1. / atlases.0 as f32, 1. / atlases.1 as f32, 0., 0.]];
        if frame != self.frame_holds {
            gpu.replace(&self.frame, &frame)?;
            self.frame_holds = frame;
        }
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
    [
        [item.offset.x, item.offset.y, item.zoom, item.opacity],
        [x as f32, y as f32, (x + w) as f32, (y + h) as f32],
        item.cut.map_or(NO_CLIP, |c| [c.x, c.y, c.right(), c.bottom()]),
        [item.turn[0], item.turn[1], 0., 0.],
    ]
}

/// The device pixels a call is cut to, or `None` when none of it lies inside a target of `size`.
pub fn device_clip(clip: Rect, scale: f32, (tw, th): (usize, usize)) -> Option<Px> {
    let x0 = (clip.x * scale).floor().max(0.) as usize;
    let y0 = (clip.y * scale).floor().max(0.) as usize;
    let x1 = ((clip.x + clip.w) * scale).ceil().max(0.) as usize;
    let y1 = ((clip.y + clip.h) * scale).ceil().max(0.) as usize;
    let (x0, y0, x1, y1) = (x0.min(tw), y0.min(th), x1.min(tw), y1.min(th));
    (x1 > x0 && y1 > y0).then(|| (x0 as u32, y0 as u32, (x1 - x0) as u32, (y1 - y0) as u32))
}

/// The pixels that two rectangles share, or `None` when they share none.
pub fn meet(a: Px, b: Px) -> Option<Px> {
    let (x0, y0) = (a.0.max(b.0), a.1.max(b.1));
    let (x1, y1) = ((a.0 + a.2).min(b.0 + b.2), (a.1 + a.3).min(b.1 + b.3));
    (x1 > x0 && y1 > y0).then(|| (x0, y0, x1 - x0, y1 - y0))
}

/// A call's range of instances, cut to the `count` that the layer holds.
/// `None` when no instance is left to draw.
pub fn clamp_range(start: u32, len: u32, count: u32) -> Option<(u32, u32)> {
    let len = len.min(count.saturating_sub(start));
    (len > 0).then_some((start, len))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_draw_range_is_cut_to_the_instances_uploaded() {
        assert_eq!(clamp_range(0, 5, 10), Some((0, 5)));
        assert_eq!(clamp_range(8, 5, 10), Some((8, 2)));
        assert_eq!(clamp_range(10, 5, 10), None);
        assert_eq!(clamp_range(12, 5, 10), None);
        assert_eq!(clamp_range(3, 0, 10), None);
    }

    #[test]
    fn a_clip_covers_every_pixel_it_touches_and_stays_in_the_target() {
        let clip = |x, y, w, h| device_clip(Rect { x, y, w, h }, 2., (100, 80));
        assert_eq!(clip(1.2, 0., 3., 5.), Some((2, 0, 7, 10)));
        assert_eq!(clip(-10., -10., 1000., 1000.), Some((0, 0, 100, 80)));
        assert_eq!(clip(50., 0., 5., 5.), None);
        assert_eq!(clip(3., 3., 0., 5.), None);
    }
}
