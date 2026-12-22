//! What Organza has of its own for Linux: the services of the desktop, which it
//! reaches over D-Bus itself, and its own way to the system's libraries.
//! `organza-desktop` has the window.
#![deny(unsafe_code)]
#![warn(missing_docs)]

pub mod dbus;
mod file_dialog;
#[cfg(target_os = "linux")]
#[allow(unsafe_code)]
#[cfg_attr(not(test), expect(dead_code, unused_macros, reason = "the window, the renderer and the text come next"))]
mod sys;

pub use file_dialog::choose_files;
#[cfg(target_os = "linux")]
pub use file_dialog::show_file_dialog;
