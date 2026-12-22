//! The display that a window is on.

use std::ptr;

use crate::sys::win32::*;
use crate::sys::{Handle, Hwnd};

/// The display that has most of `window`, or the nearest one. It stays the same as long as the display is there.
pub(crate) fn of(window: Hwnd) -> Handle {
    MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST)
}

/// How many frames a second `display` shows, when it says so.
pub(crate) fn refresh_rate(display: Handle) -> Option<f32> {
    let info = MONITORINFO { size: size_of::<MONITORINFOEXW>() as u32, ..MONITORINFO::default() };
    let mut named = MONITORINFOEXW { info, name: [0; 32] };
    let mut mode = DEVMODEW { size: size_of::<DEVMODEW>() as u16, ..DEVMODEW::default() };
    // SAFETY: the size says that there is room for the name, which the system ends with a zero.
    // The mode has its size too.
    let found = unsafe {
        GetMonitorInfoW(display, ptr::from_mut(&mut named).cast()) != 0
            && EnumDisplaySettingsW(named.name.as_ptr(), ENUM_CURRENT_SETTINGS, &mut mode) != 0
    };
    // Zero and one stand for a rate that the hardware chose and nobody knows.
    (found && mode.frequency > 1).then_some(mode.frequency as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_display_says_how_often_it_shows_a_frame() {
        let rate = refresh_rate(of(ptr::null_mut()));
        assert!(rate.is_none_or(|rate| (2. ..=1000.).contains(&rate)), "{rate:?}");
        assert_eq!(refresh_rate(ptr::null_mut()), None, "no display");
        assert_eq!((size_of::<MONITORINFOEXW>(), size_of::<DEVMODEW>()), (104, 220), "as in the system's headers");
    }
}
