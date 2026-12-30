//! Organza on Linux: a window of Wayland or X11, a [`Renderer`] that draws with Vulkan, the [`Text`] of the system's
//! fonts, and the services of the desktop. It speaks to the server of the windows and over D-Bus itself, and opens
//! the libraries of the system when it runs.
//!
//! On Android the same renderer draws a page that fills the screen. `android/org/organza/OrganzaActivity.java` in this
//! crate starts the program there, and gives it the fingers, the keyboard and the letters. The guide says how to make
//! an app of it, in "On Android".
#![deny(unsafe_code)]
#![warn(missing_docs)]

#[cfg(any(target_os = "linux", all(windows, test)))]
mod access;
#[cfg(target_os = "android")]
mod android;
#[cfg(target_os = "linux")]
mod copied;
#[cfg(target_os = "linux")]
mod cursors;
#[cfg(not(target_os = "android"))]
pub mod dbus;
#[cfg(not(target_os = "android"))]
mod file_dialog;
#[cfg(any(target_os = "linux", windows))]
mod headless;
#[cfg(target_os = "linux")]
mod keyboard;
#[cfg(any(target_os = "linux", test))]
mod notifications;
#[cfg(target_os = "linux")]
mod pictures;
#[cfg(any(target_os = "linux", target_os = "android", windows))]
#[allow(unsafe_code)]
mod renderer;
#[cfg(any(target_os = "linux", all(windows, test)))]
mod settings;
#[cfg(any(target_os = "linux", target_os = "android", windows))]
#[allow(unsafe_code)]
mod sys;
#[cfg(any(target_os = "linux", windows))]
mod text;
#[cfg(any(target_os = "linux", all(windows, test)))]
mod title_bar;
#[cfg(not(target_os = "android"))]
mod uris;
#[cfg(target_os = "linux")]
mod wayland;
#[cfg(target_os = "linux")]
mod window;
#[cfg(target_os = "linux")]
mod x11;

#[cfg(target_os = "android")]
pub use android::{dark_appearance, load_image_covering, on_main, on_window, run};
#[cfg(not(target_os = "android"))]
pub use file_dialog::choose_files;
#[cfg(target_os = "linux")]
pub use file_dialog::show_file_dialog;
#[cfg(any(target_os = "linux", windows))]
pub use headless::Headless;
#[cfg(target_os = "linux")]
pub use pictures::load_image_covering;
#[cfg(any(target_os = "linux", target_os = "android", windows))]
pub use renderer::Renderer;
#[cfg(target_os = "linux")]
pub use settings::dark_appearance;
#[cfg(any(target_os = "linux", windows))]
pub use text::Text;
#[cfg(target_os = "linux")]
pub use window::{on_main, on_window, run};
