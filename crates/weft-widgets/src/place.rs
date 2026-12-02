//! Where a popup sits next to its anchor: below it when there is room, above
//! it when there is not, and always inside the window.

use weft::{Point, Rect, Size, point};

/// The top-left corner of a box of `size` placed below `anchor`, `gap` away,
/// or above it when there is no room below. Its left edge is `x`, moved to
/// keep it inside the window.
pub(crate) fn place(anchor: Rect, size: Size, window: Size, x: f32, gap: f32) -> Point {
    let below = anchor.bottom() + gap;
    let y = if below + size.h <= window.h { below } else { anchor.y - gap - size.h };
    point(inside(x, size.w, window.w), inside(y, size.h, window.h))
}

/// Moves a span of `len` that starts at `v` so that it ends inside `bound`,
/// and never starts before 0.
fn inside(v: f32, len: f32, bound: f32) -> f32 {
    v.min(bound - len).max(0.)
}

#[cfg(test)]
mod tests {
    use weft::{Rect, point, size};

    use super::place;

    #[test]
    fn a_box_goes_below_its_anchor_when_there_is_room() {
        let p = place(Rect::new(10., 10., 50., 20.), size(30., 40.), size(200., 200.), 10., 6.);
        assert_eq!(p, point(10., 36.));
    }

    #[test]
    fn a_box_goes_above_its_anchor_when_there_is_no_room_below() {
        let p = place(Rect::new(10., 180., 50., 20.), size(30., 40.), size(200., 200.), 10., 6.);
        assert_eq!(p, point(10., 134.));
    }

    #[test]
    fn the_box_is_moved_left_to_stay_inside_the_window_and_right_to_stay_inside_the_left_edge() {
        let p = place(Rect::new(190., 10., 5., 20.), size(30., 40.), size(200., 200.), 190., 6.);
        assert_eq!(p.x, 170.);
        let p = place(Rect::new(0., 10., 5., 20.), size(30., 40.), size(200., 200.), -5., 6.);
        assert_eq!(p.x, 0.);
    }

    #[test]
    fn a_box_taller_than_the_window_starts_at_the_top() {
        let p = place(Rect::new(10., 10., 50., 20.), size(30., 300.), size(200., 200.), 10., 6.);
        assert_eq!(p.y, 0.);
    }
}
