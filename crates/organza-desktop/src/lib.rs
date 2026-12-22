//! Organza on Windows, Linux and macOS: a window that runs an app, and a
//! headless app that runs the same frames without one. On Windows it is
//! `organza-windows`, which calls the system itself. Elsewhere it draws with
//! wgpu in a window of winit.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

#[cfg(not(windows))]
mod atlas;
#[cfg(not(windows))]
mod clipboard;
#[cfg(not(windows))]
mod file_dialog;
#[cfg(not(windows))]
mod headless;
#[cfg(not(windows))]
mod renderer;
#[cfg(not(windows))]
mod text;
#[cfg(not(windows))]
mod window;
#[cfg(not(windows))]
mod words;

#[cfg(not(windows))]
pub use headless::Headless;
pub use organza::{App, FrameInfo, WindowIcon, WindowOptions};
pub use organza_shell::{Edge, KeyName, KeyPress, Modifiers, Shell, Turn, Wheel};
#[cfg(windows)]
pub use organza_windows::{Headless, Renderer, Text, dark_appearance, on_main, run};
#[cfg(not(windows))]
pub use renderer::Renderer;
#[cfg(not(windows))]
pub use text::Text;
#[cfg(not(windows))]
pub use window::{dark_appearance, on_main, run};
