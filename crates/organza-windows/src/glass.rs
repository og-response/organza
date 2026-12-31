//! The system's glass behind a window: the material that Windows 11 has for it from version 22H2 on.
//!
//! The compositor puts the material behind the whole window, so the page is drawn over
//! nothing ([`crate::renderer`]) and every part of it that has no colour shows the material.

use std::ptr;

use crate::sys::Hwnd;
use crate::sys::win32::*;
use crate::{border, theme};

/// Whether the system has a material for a window.
pub(crate) fn is_there(window: Hwnd) -> bool {
    set_material(window, DWMSBT_NONE)
}

/// Puts the material behind `window`, dark or light, or takes it away. A window without `decorations` keeps its shadow.
pub(crate) fn show(window: Hwnd, dark: Option<bool>, decorations: bool) {
    set_material(window, if dark.is_some() { DWMSBT_TRANSIENTWINDOW } else { DWMSBT_NONE });
    border::reach_in(window, dark.is_some(), decorations);
    theme::look(window, dark.unwrap_or_else(theme::dark_appearance));
}

fn set_material(window: Hwnd, material: i32) -> bool {
    // SAFETY: the attribute is a number of four bytes.
    let answer =
        unsafe { DwmSetWindowAttribute(window, DWMWA_SYSTEMBACKDROP_TYPE, ptr::from_ref(&material).cast(), 4) };
    answer.0 >= 0
}
