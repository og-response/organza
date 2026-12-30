//! The pointer: its shapes, the wheel, and which part of the system's frame an
//! edge of the page stands for.

use std::ptr;

use organza::{Cursor, PointerButton};
use organza_shell::{Edge, Wheel};

use crate::sys::Handle;
use crate::sys::win32::*;

/// The number of the system's shape for a cursor, or 0 for no pointer. Windows has no hands that take
/// hold of something, so those are the four arrows. It has no shapes for a drop, a menu and a magnifying glass.
pub(crate) fn shape(cursor: Cursor) -> u16 {
    match cursor {
        Cursor::Default | Cursor::ContextMenu | Cursor::Alias | Cursor::Copy | Cursor::ZoomIn | Cursor::ZoomOut => {
            IDC_ARROW
        }
        Cursor::Pointer => IDC_HAND,
        Cursor::Text | Cursor::VerticalText => IDC_IBEAM,
        Cursor::Crosshair => IDC_CROSS,
        Cursor::Grab | Cursor::Grabbing | Cursor::Move => IDC_SIZEALL,
        Cursor::NotAllowed => IDC_NO,
        Cursor::ResizeX | Cursor::ResizeColumn | Cursor::ResizeLeft | Cursor::ResizeRight => IDC_SIZEWE,
        Cursor::ResizeY | Cursor::ResizeRow | Cursor::ResizeUp | Cursor::ResizeDown => IDC_SIZENS,
        Cursor::ResizeNwse => IDC_SIZENWSE,
        Cursor::ResizeNesw => IDC_SIZENESW,
        Cursor::Help => IDC_HELP,
        Cursor::Progress => IDC_APPSTARTING,
        Cursor::Wait => IDC_WAIT,
        Cursor::Hidden => 0,
    }
}

/// The number of the system's shape over an edge of the window.
pub(crate) fn edge_shape(edge: Edge) -> u16 {
    match edge {
        Edge::Top | Edge::Bottom => IDC_SIZENS,
        Edge::Left | Edge::Right => IDC_SIZEWE,
        Edge::TopLeft | Edge::BottomRight => IDC_SIZENWSE,
        Edge::TopRight | Edge::BottomLeft => IDC_SIZENESW,
    }
}

/// The system's shape of this number. It is shared, and never freed. Null, for 0, shows no pointer.
pub(crate) fn load(shape: u16) -> Handle {
    if shape == 0 {
        return ptr::null_mut();
    }
    // SAFETY: a name below 65536 is a number, which the system does not read through.
    unsafe { LoadCursorW(ptr::null_mut(), ptr::without_provenance(usize::from(shape))) }
}

/// The part of the frame that the system resizes the window by for an edge.
pub(crate) fn frame_part(edge: Edge) -> u16 {
    match edge {
        Edge::Top => HTTOP,
        Edge::Bottom => HTBOTTOM,
        Edge::Left => HTLEFT,
        Edge::Right => HTRIGHT,
        Edge::TopLeft => HTTOPLEFT,
        Edge::TopRight => HTTOPRIGHT,
        Edge::BottomLeft => HTBOTTOMLEFT,
        Edge::BottomRight => HTBOTTOMRIGHT,
    }
}

/// The page's name for the button that a message of a press other than of the main one is about.
pub(crate) fn other_button(message: u32, w: usize) -> Option<PointerButton> {
    match (message, halves(w).1) {
        (WM_RBUTTONDOWN, _) => Some(PointerButton::Secondary),
        (WM_MBUTTONDOWN, _) => Some(PointerButton::Middle),
        (WM_XBUTTONDOWN, 1) => Some(PointerButton::Back),
        (WM_XBUTTONDOWN, 2) => Some(PointerButton::Forward),
        _ => None,
    }
}

/// The movement of a wheel message. A finer wheel sends parts of a line. The
/// wheel that tilts counts to the right, and Organza to the left.
pub(crate) fn wheel(message: u32, w: usize) -> Wheel {
    let lines = f32::from(halves(w).1 as i16) / WHEEL_DELTA;
    if message == WM_MOUSEHWHEEL { Wheel::Lines { x: -lines, y: 0. } } else { Wheel::Lines { x: 0., y: lines } }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_organza_cursor_has_a_shape_of_the_system() {
        let shapes = [
            (Cursor::Default, IDC_ARROW),
            (Cursor::Pointer, IDC_HAND),
            (Cursor::Text, IDC_IBEAM),
            (Cursor::Crosshair, IDC_CROSS),
            (Cursor::Grab, IDC_SIZEALL),
            (Cursor::Grabbing, IDC_SIZEALL),
            (Cursor::NotAllowed, IDC_NO),
            (Cursor::ResizeX, IDC_SIZEWE),
            (Cursor::ResizeY, IDC_SIZENS),
        ];
        for (cursor, number) in shapes {
            assert_eq!(shape(cursor), number);
        }
        for cursor in Cursor::ALL {
            assert_eq!(load(shape(cursor)).is_null(), cursor == Cursor::Hidden, "{cursor:?}");
        }
    }

    #[test]
    fn every_edge_has_its_shape_and_its_part_of_the_frame() {
        let edges = [
            (Edge::Top, IDC_SIZENS, HTTOP),
            (Edge::Bottom, IDC_SIZENS, HTBOTTOM),
            (Edge::Left, IDC_SIZEWE, HTLEFT),
            (Edge::Right, IDC_SIZEWE, HTRIGHT),
            (Edge::TopLeft, IDC_SIZENWSE, HTTOPLEFT),
            (Edge::TopRight, IDC_SIZENESW, HTTOPRIGHT),
            (Edge::BottomLeft, IDC_SIZENESW, HTBOTTOMLEFT),
            (Edge::BottomRight, IDC_SIZENWSE, HTBOTTOMRIGHT),
        ];
        for (edge, number, part) in edges {
            assert_eq!((edge_shape(edge), frame_part(edge)), (number, part));
            assert!(!load(number).is_null(), "the system has {edge:?}");
        }
    }

    #[test]
    fn every_button_beside_the_main_one_has_its_name() {
        let side = |button: usize| other_button(WM_XBUTTONDOWN, button << 16 | MK_LBUTTON);
        assert_eq!([side(1), side(2), side(3)], [Some(PointerButton::Back), Some(PointerButton::Forward), None]);
        assert_eq!(other_button(WM_RBUTTONDOWN, 2), Some(PointerButton::Secondary));
        assert_eq!(other_button(WM_MBUTTONDOWN, 16), Some(PointerButton::Middle));
        assert_eq!(other_button(WM_LBUTTONDOWN, 1), None);
    }

    #[test]
    fn a_wheel_has_two_axes_and_parts_of_a_line() {
        let turned = |delta: i16| usize::from(delta as u16) << 16 | MK_LBUTTON;
        assert_eq!(wheel(WM_MOUSEWHEEL, turned(120)), Wheel::Lines { x: 0., y: 1. });
        assert_eq!(wheel(WM_MOUSEWHEEL, turned(-30)), Wheel::Lines { x: 0., y: -0.25 });
        assert_eq!(wheel(WM_MOUSEHWHEEL, turned(240)), Wheel::Lines { x: -2., y: 0. });
    }
}
