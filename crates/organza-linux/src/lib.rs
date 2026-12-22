//! What Organza has of its own for Linux: a [`Renderer`] that draws with Vulkan, the
//! [`Text`] of the system's fonts, the services of the desktop, which it reaches
//! over D-Bus itself, and its own way to the system's libraries.
//! `organza-desktop` has the window.
#![deny(unsafe_code)]
#![warn(missing_docs)]

#[cfg(any(target_os = "linux", windows))]
mod atlas;
pub mod dbus;
mod file_dialog;
#[cfg(any(target_os = "linux", windows))]
mod headless;
#[cfg(target_os = "linux")]
#[expect(dead_code, reason = "the window comes next")]
mod keyboard;
#[cfg(any(target_os = "linux", windows))]
#[allow(unsafe_code)]
mod renderer;
#[cfg(any(target_os = "linux", test))]
mod settings;
#[cfg(any(target_os = "linux", windows))]
#[allow(unsafe_code)]
mod sys;
#[cfg(any(target_os = "linux", windows))]
mod text;

pub use file_dialog::choose_files;
#[cfg(target_os = "linux")]
pub use file_dialog::show_file_dialog;
#[cfg(any(target_os = "linux", windows))]
pub use headless::Headless;
#[cfg(any(target_os = "linux", windows))]
pub use renderer::Renderer;
#[cfg(target_os = "linux")]
pub use settings::dark_appearance;
#[cfg(any(target_os = "linux", windows))]
pub use text::Text;
