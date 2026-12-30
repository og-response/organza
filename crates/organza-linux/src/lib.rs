//! Organza on Linux: a window of Wayland or X11, a [`Renderer`] that draws with Vulkan, the [`Text`] of the system's
//! fonts, and the services of the desktop. It speaks to the server of the windows and over D-Bus itself, and opens
//! the libraries of the system when it runs.
#![deny(unsafe_code)]
#![warn(missing_docs)]

#[cfg(any(target_os = "linux", all(windows, test)))]
mod access;
#[cfg(any(target_os = "linux", windows))]
mod atlas;
#[cfg(target_os = "linux")]
mod copied;
#[cfg(target_os = "linux")]
mod cursors;
pub mod dbus;
mod file_dialog;
#[cfg(any(target_os = "linux", windows))]
mod headless;
#[cfg(target_os = "linux")]
mod keyboard;
#[cfg(any(target_os = "linux", test))]
mod notifications;
#[cfg(target_os = "linux")]
mod pictures;
#[cfg(any(target_os = "linux", windows))]
#[allow(unsafe_code)]
mod renderer;
#[cfg(any(target_os = "linux", all(windows, test)))]
mod settings;
#[cfg(any(target_os = "linux", windows))]
#[allow(unsafe_code)]
mod sys;
#[cfg(any(target_os = "linux", windows))]
mod text;
#[cfg(any(target_os = "linux", all(windows, test)))]
mod title_bar;
mod uris;
#[cfg(target_os = "linux")]
mod wayland;
#[cfg(target_os = "linux")]
mod window;
#[cfg(target_os = "linux")]
mod x11;

pub use file_dialog::choose_files;
#[cfg(target_os = "linux")]
pub use file_dialog::show_file_dialog;
#[cfg(any(target_os = "linux", windows))]
pub use headless::Headless;
#[cfg(target_os = "linux")]
pub use pictures::load_image_covering;
#[cfg(any(target_os = "linux", windows))]
pub use renderer::Renderer;
#[cfg(target_os = "linux")]
pub use settings::dark_appearance;
#[cfg(any(target_os = "linux", windows))]
pub use text::Text;
#[cfg(target_os = "linux")]
pub use window::{on_main, on_window, run};
