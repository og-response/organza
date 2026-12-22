//! What Organza has of its own for Linux: the services of the desktop, which it
//! reaches over D-Bus itself. `organza-desktop` has the window.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

pub mod dbus;
mod file_dialog;

pub use file_dialog::choose_files;
#[cfg(target_os = "linux")]
pub use file_dialog::show_file_dialog;
