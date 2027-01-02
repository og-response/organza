//! The system's close, minimize and zoom buttons over a page that has the place of the title bar.

use organza::Rect;

use crate::sys::Retained;
use crate::sys::appkit::{NSView, NSWindow, NSWindowButton, NSWindowStyleMask};
use crate::sys::geometry::{CGPoint, CGRect, CGSize};

const KINDS: [NSWindowButton; 3] =
    [NSWindowButton::CloseButton, NSWindowButton::MiniaturizeButton, NSWindowButton::ZoomButton];

fn buttons(window: &NSWindow) -> Vec<Retained<NSView>> {
    KINDS.into_iter().filter_map(|kind| window.standard_button(kind)).collect()
}

pub(crate) fn hide(window: &NSWindow) {
    for button in buttons(window) {
        button.set_hidden(true);
    }
}

/// Puts the upper left corner of the first button at `at`, in points from that of the window, and the others beside it
/// as the system has them. With a page `zoom` times as large, the middle of the first button goes `zoom` times as far
/// from that corner, and so stays in the middle of the row it was in: the system's buttons do not grow.
/// Answers where they all are, or `None` in full screen, where the system keeps them.
///
/// The system puts them back when it lays out its title bar, so this runs after each time it did.
pub(crate) fn place(window: &NSWindow, at: CGPoint, zoom: f64) -> Option<Rect> {
    if window.style().contains(NSWindowStyleMask::FullScreen) {
        return None;
    }
    let buttons = buttons(window);
    let frames: Vec<CGRect> = buttons.iter().map(|button| button.frame()).collect();
    let left = frames.iter().map(|f| f.origin.x).reduce(f64::min)?;
    let right = frames.iter().map(|f| f.origin.x + f.size.width).reduce(f64::max)?;
    let height = frames.iter().map(|f| f.size.height).reduce(f64::max)?;
    let at = zoomed(at, CGSize { width: frames[0].size.width, height }, zoom, window.scale());
    // The bar and what holds it. A button outside of them would be cut off and take no press.
    let bar = buttons[0].superview()?;
    let holder = bar.superview()?;
    let room = height + 2. * at.y;
    let frame = holder.frame();
    let top = window.frame().size.height - room;
    move_to(
        &holder,
        CGRect { origin: CGPoint { y: top, ..frame.origin }, size: CGSize { height: room, ..frame.size } },
    );
    for (button, frame) in buttons.iter().zip(frames) {
        // As far from the lower edge as from the upper one.
        let origin = CGPoint { x: at.x + frame.origin.x - left, y: at.y };
        move_to(button, CGRect { origin, ..frame });
    }
    Some(Rect::new(at.x as f32, at.y as f32, (right - left) as f32, height as f32))
}

/// The place of a button of `size` that is at `at` without the zoom, on a whole pixel of a display with this `scale`.
fn zoomed(at: CGPoint, size: CGSize, zoom: f64, scale: f64) -> CGPoint {
    let away = |at: f64, size: f64| (((at + size / 2.) * zoom - size / 2.) * scale).round().max(0.) / scale;
    if zoom == 1. { at } else { CGPoint { x: away(at.x, size.width), y: away(at.y, size.height) } }
}

/// Moves a view that is somewhere else: a new frame makes the system lay out and draw again.
fn move_to(view: &NSView, frame: CGRect) {
    if view.frame() != frame {
        view.set_frame(frame);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_middle_of_a_button_follows_the_zoom_of_the_page() {
        let (at, size) = (CGPoint { x: 18., y: 16. }, CGSize { width: 14., height: 14. });
        let place = |zoom, scale| {
            let at = zoomed(at, size, zoom, scale);
            (at.x, at.y)
        };
        assert_eq!(place(1., 2.), (18., 16.));
        assert_eq!(place(2., 2.), (43., 39.));
        assert_eq!(place(1.25, 2.), (24.5, 22.), "on whole pixels");
        assert_eq!(place(1.25, 1.), (24., 22.), "on whole pixels");
        assert_eq!(place(0.25, 1.), (0., 0.), "in the window");
    }
}
