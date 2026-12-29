//! Where a draw call lands on the target, in whole device pixels.

use organza::Rect;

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
