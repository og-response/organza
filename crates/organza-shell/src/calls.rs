//! Where a draw call lands on the target, in whole device pixels, and what its shader is told.

use organza::scene::{DrawItem, NO_CLIP};
use organza::{Color, Rect, Warp};

use crate::blur::Blur;
use crate::damage::Px;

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

/// The numbers that a shader of WGSL gets for one call: `place`, `bounds`, `cut`, `turn` and `warp`.
pub type CallNumbers = [[f32; 4]; 5];

/// How a shader maps a point of the layer of a turned call: `x * turn.xy + y * turn.zw`, times the zoom that comes back
/// with the offset, and for a call that stands in depth over `x * warp.x + y * warp.y + warp.z`. The last number of
/// `warp` is 1 for such a call.
pub struct Mapped {
    /// The offset and the zoom.
    pub place: [f32; 3],
    /// Where a step along the x axis goes, and one along the y axis.
    pub turn: [f32; 4],
    /// What a step along each axis adds to the distance from the eye, that of the origin, and whether there is one.
    pub warp: [f32; 4],
}

/// The numbers that say where `item` lands.
pub fn mapped(item: &DrawItem) -> Mapped {
    if let Some(Warp { x, y, at }) = item.warp {
        return Mapped { place: [at[0], at[1], 1.], turn: [x[0], x[1], y[0], y[1]], warp: [x[2], y[2], at[2], 1.] };
    }
    let [cos, sin] = item.turn;
    Mapped { place: [item.offset.x, item.offset.y, item.zoom], turn: [cos, sin, -sin, cos], warp: [0., 0., 1., 0.] }
}

/// The numbers of the call `item`, which is cut to `bounds`. A turned call is cut by the scissor, not by them.
pub fn numbers(item: &DrawItem, (x, y, w, h): Px) -> CallNumbers {
    let Mapped { place: [left, top, zoom], turn, warp } = mapped(item);
    [
        [left, top, zoom, item.opacity],
        [x as f32, y as f32, (x + w) as f32, (y + h) as f32],
        item.cut.map_or(NO_CLIP, |c| [c.x, c.y, c.right(), c.bottom()]),
        turn,
        warp,
    ]
}

/// The numbers of the frame that follow those of a call: the size of the target and the scale, and
/// one over the `sides` of the atlases. The call that draws `blur` also has where its picture lies, as [`Blur::place`] says.
pub fn frame_numbers(size: (usize, usize), scale: f32, sides: [f32; 2], blur: Option<&Blur>) -> [[f32; 4]; 2] {
    let [x, y, per] = blur.map_or([0.; 3], Blur::place);
    [[size.0 as f32, size.1 as f32, scale, per], [sides[0], sides[1], x, y]]
}

/// The colour below the page: that of `backdrop`, which [`organza::Ui::backdrop`] gives, or `clear`.
pub fn below(clear: Color, backdrop: Option<u32>) -> [f32; 4] {
    backdrop.map_or([clear.r, clear.g, clear.b, clear.a], |c| {
        let channel = |shift: u32| ((c >> shift) & 0xff) as f32 / 255.;
        [channel(0), channel(8), channel(16), 1.]
    })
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

    #[test]
    fn rectangles_meet_in_the_pixels_of_both() {
        assert_eq!(meet((0, 0, 10, 10), (5, 6, 10, 10)), Some((5, 6, 5, 4)));
        assert_eq!(meet((0, 0, 10, 10), (10, 0, 5, 5)), None);
    }
}
