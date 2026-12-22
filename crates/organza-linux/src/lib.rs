//! What Organza has of its own for Linux: the services of the desktop, which it
//! reaches over D-Bus itself, and its own way to the system's libraries.
//! `organza-desktop` has the window.
#![deny(unsafe_code)]
#![warn(missing_docs)]

pub mod dbus;
mod file_dialog;
#[cfg(any(target_os = "linux", windows))]
#[allow(unsafe_code)]
#[expect(dead_code, reason = "the renderer comes next")]
mod sys;

pub use file_dialog::choose_files;
#[cfg(target_os = "linux")]
pub use file_dialog::show_file_dialog;
