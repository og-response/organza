//! The system's glass behind a window: the material that Windows 11 has for it from version 22H2 on.
//!
//! The compositor puts the material behind the whole window, so the page is drawn over
//! nothing ([`crate::renderer`]) and every part of it that has no colour shows the material.

use std::ptr;

use crate::sys::Hwnd;
use crate::sys::win32::*;
use crate::{border, theme};

/// What is behind a window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Material {
    pub(crate) dark: bool,
    /// Whether the page has glass now, and shows it. Otherwise it may have some later: its frames cover
    /// the material but for a moment, when the window grows before the frame of the new size is there.
    pub(crate) shows: bool,
}

/// Whether the system has a material for a window.
pub(crate) fn is_there(window: Hwnd) -> bool {
    set_material(window, DWMSBT_NONE)
}

/// Puts `material` behind `window`, or takes it away. A window without `decorations` keeps its shadow.
pub(crate) fn show(window: Hwnd, material: Option<Material>, decorations: bool) {
    let shows = material.is_some_and(|material| material.shows);
    set_material(
        window,
        match material {
            None => DWMSBT_NONE,
            Some(_) if shows => DWMSBT_TRANSIENTWINDOW,
            Some(_) => DWMSBT_MAINWINDOW,
        },
    );
    border::reach_in(window, shows, decorations);
    theme::look(window, material.map_or_else(theme::dark_appearance, |material| material.dark));
}

fn set_material(window: Hwnd, material: i32) -> bool {
    // SAFETY: the attribute is a number of four bytes.
    let answer =
        unsafe { DwmSetWindowAttribute(window, DWMWA_SYSTEMBACKDROP_TYPE, ptr::from_ref(&material).cast(), 4) };
    answer.0 >= 0
}
