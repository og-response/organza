//! What Organza has of its own for Linux: a [`Renderer`] that draws with Vulkan, the
//! services of the desktop, which it reaches over D-Bus itself, and its own way
//! to the system's libraries. `organza-desktop` has the window and the text.
#![deny(unsafe_code)]
#![warn(missing_docs)]

#[cfg(any(target_os = "linux", windows))]
#[cfg_attr(not(test), expect(dead_code, reason = "the text comes next"))]
mod atlas;
pub mod dbus;
mod file_dialog;
#[cfg(any(target_os = "linux", windows))]
mod headless;
#[cfg(any(target_os = "linux", windows))]
#[allow(unsafe_code)]
mod renderer;
#[cfg(any(target_os = "linux", windows))]
#[allow(unsafe_code)]
mod sys;

pub use file_dialog::choose_files;
#[cfg(target_os = "linux")]
pub use file_dialog::show_file_dialog;
#[cfg(any(target_os = "linux", windows))]
pub use headless::Headless;
#[cfg(any(target_os = "linux", windows))]
pub use renderer::Renderer;
