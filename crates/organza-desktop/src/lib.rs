//! Organza on Windows, Linux and macOS: a window that runs an app, and a
//! headless app that runs the same frames without one. On Windows it is
//! `organza-windows` and on Linux `organza-linux`, which call the system
//! themselves. Elsewhere it draws with wgpu in a window of winit.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

#[cfg(not(any(windows, target_os = "linux")))]
mod atlas;
#[cfg(not(any(windows, target_os = "linux")))]
mod clipboard;
#[cfg(not(any(windows, target_os = "linux")))]
mod file_dialog;
#[cfg(not(any(windows, target_os = "linux")))]
mod headless;
#[cfg(not(any(windows, target_os = "linux")))]
mod renderer;
#[cfg(not(any(windows, target_os = "linux")))]
mod text;
#[cfg(not(any(windows, target_os = "linux")))]
mod window;
#[cfg(not(any(windows, target_os = "linux")))]
mod words;

#[cfg(not(any(windows, target_os = "linux")))]
pub use headless::Headless;
pub use organza::{App, FrameInfo, WindowIcon, WindowOptions};
#[cfg(target_os = "linux")]
pub use organza_linux::{Headless, Renderer, Text, dark_appearance, on_main, run};
pub use organza_shell::{Edge, KeyName, KeyPress, Modifiers, Shell, Turn, Wheel};
#[cfg(windows)]
pub use organza_windows::{Headless, Renderer, Text, dark_appearance, on_main, run};
#[cfg(not(any(windows, target_os = "linux")))]
pub use renderer::Renderer;
#[cfg(not(any(windows, target_os = "linux")))]
pub use text::Text;
#[cfg(not(any(windows, target_os = "linux")))]
pub use window::{dark_appearance, on_main, run};
