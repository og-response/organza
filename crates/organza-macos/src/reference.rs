//! Icons drawn by Core Graphics: the reference that Organza's rasterizer is
//! checked against and timed against. The same outline, fitted the same way,
//! into an alpha-only bitmap whose rows run from the top.

use objc2_core_foundation::CGFloat;
use objc2_core_graphics::{
    CGBitmapContextCreate, CGColorSpace, CGContext, CGImageAlphaInfo, CGLineCap, CGLineJoin, CGPathDrawingMode,
};
use organza::{FillRule, Icon, Path, Segment};

/// The icon's coverage in a `width` by `height` alpha-only bitmap drawn by
/// Core Graphics, one byte per pixel, row by row from the top. Empty when
/// either side is zero.
pub fn rasterize_icon(icon: &Icon, width: u32, height: u32) -> Vec<u8> {
    let (w, h) = (width as usize, height as usize);
    let mut bytes = vec![0u8; w * h];
    if w == 0 || h == 0 {
        return bytes;
    }
    let Some(gray) = CGColorSpace::new_device_gray() else { return bytes };
    // SAFETY: `bytes` holds `w * h` bytes and outlives the context, which is
    // dropped at the end of this block.
    {
        let context = unsafe {
            CGBitmapContextCreate(bytes.as_mut_ptr().cast(), w, h, 8, w, Some(&gray), CGImageAlphaInfo::Only.0)
        };
        let Some(context) = context else { return bytes };
        draw(&context, icon, w, h);
    }
    bytes
}

/// Draws each shape's outline: its fill with the rule, then its stroke, one
/// over the other, as Organza combines them.
fn draw(context: &CGContext, icon: &Icon, w: usize, h: usize) {
    let view = icon.view_box();
    let drawn = icon.fitted(w as u32, h as u32);
    let scale = drawn.w / view.w;
    // Bitmap rows run top to bottom, and Core Graphics' y axis points up.
    let at = |x: f32, y: f32| -> (CGFloat, CGFloat) {
        let (dx, dy) = (drawn.x + (x - view.x) * scale, drawn.y + (y - view.y) * scale);
        (dx as CGFloat, (h as f32 - dy) as CGFloat)
    };
    for shape in icon.shapes() {
        let mode = match (shape.fill, shape.stroke.is_some()) {
            (None, false) => continue,
            (Some(FillRule::NonZero), false) => CGPathDrawingMode::Fill,
            (Some(FillRule::EvenOdd), false) => CGPathDrawingMode::EOFill,
            (None, true) => CGPathDrawingMode::Stroke,
            (Some(FillRule::NonZero), true) => CGPathDrawingMode::FillStroke,
            (Some(FillRule::EvenOdd), true) => CGPathDrawingMode::EOFillStroke,
        };
        if let Some(width) = shape.stroke {
            CGContext::set_line_width(Some(context), (width * scale) as CGFloat);
            CGContext::set_line_cap(Some(context), CGLineCap::Round);
            CGContext::set_line_join(Some(context), CGLineJoin::Round);
        }
        build(context, &shape.path, &at);
        CGContext::draw_path(Some(context), mode);
    }
}

/// Adds a Organza path to the context's current path.
fn build(context: &CGContext, path: &Path, at: &impl Fn(f32, f32) -> (CGFloat, CGFloat)) {
    let cx = Some(context);
    for segment in &path.segments {
        match *segment {
            Segment::Move(p) => {
                let (x, y) = at(p.x, p.y);
                CGContext::move_to_point(cx, x, y);
            }
            Segment::Line(p) => {
                let (x, y) = at(p.x, p.y);
                CGContext::add_line_to_point(cx, x, y);
            }
            Segment::Cubic(c1, c2, p) => {
                let (x1, y1) = at(c1.x, c1.y);
                let (x2, y2) = at(c2.x, c2.y);
                let (x, y) = at(p.x, p.y);
                CGContext::add_curve_to_point(cx, x1, y1, x2, y2, x, y);
            }
            Segment::Close => CGContext::close_path(cx),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Mean absolute difference over the pixels either mask covers, as a
    /// fraction of full coverage.
    fn mean_difference(a: &[u8], b: &[u8]) -> f32 {
        let (sum, count) = a
            .iter()
            .zip(b)
            .filter(|(x, y)| **x > 0 || **y > 0)
            .fold((0u32, 0u32), |(s, n), (x, y)| (s + x.abs_diff(*y) as u32, n + 1));
        sum as f32 / (count.max(1) as f32 * 255.)
    }

    #[test]
    fn every_icon_matches_core_graphics_within_four_percent_at_24_and_96_pixels() {
        for (name, svg) in organza::icons::ALL {
            let icon = Icon::from_svg(svg).unwrap();
            for size in [24, 96] {
                let mine = icon.rasterize(size, size);
                let theirs = rasterize_icon(&icon, size, size);
                let difference = mean_difference(&mine, &theirs);
                assert!(difference < 0.04, "{name} at {size} px differs by {:.2} %", difference * 100.);
            }
        }
    }

    /// No pixel of an icon at 96 px differs from Core Graphics by more than
    /// 60 of 255 levels. Most icons stay within 15. Only arrow-right reaches
    /// 55, at the tip: its shaft and its head are two outlines that overlap
    /// there, and a pixel that both cover partly is drawn a little too dark.
    /// A bigger difference would mean an outline is wrong.
    #[test]
    fn no_pixel_of_an_icon_at_96_px_is_far_from_core_graphics() {
        for (name, svg) in organza::icons::ALL {
            let icon = Icon::from_svg(svg).unwrap();
            let mine = icon.rasterize(96, 96);
            let theirs = rasterize_icon(&icon, 96, 96);
            let worst = mine.iter().zip(&theirs).map(|(a, b)| a.abs_diff(*b)).max().unwrap_or(0);
            assert!(worst <= 60, "{name} differs by {worst} levels at one pixel");
        }
    }

    #[test]
    fn core_graphics_draws_a_hole_only_with_evenodd() {
        let ring = "<svg viewBox=\"0 0 4 4\"><path fill-rule=\"evenodd\" d=\"M0 0 L4 0 L4 4 L0 4 Z M1 1 L3 1 L3 3 L1 3 Z\"/></svg>";
        let icon = Icon::from_svg(ring).unwrap();
        assert_eq!(rasterize_icon(&icon, 4, 4)[5], 0);
        let nonzero = Icon::from_svg(&ring.replace("evenodd", "nonzero")).unwrap();
        assert_eq!(rasterize_icon(&nonzero, 4, 4)[5], 255);
    }
}
