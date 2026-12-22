//! Organza on Windows, Linux and macOS: a wgpu renderer, a window (winit) that
//! runs an app, and a headless app that runs the same frames without one.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod atlas;
mod clipboard;
mod file_dialog;
mod headless;
mod renderer;
mod text;
mod window;
mod words;

pub use headless::Headless;
pub use organza::{App, FrameInfo, WindowIcon, WindowOptions};
pub use organza_shell::{Edge, KeyName, KeyPress, Modifiers, Shell, Turn, Wheel};
pub use renderer::Renderer;
pub use text::Text;
pub use window::{dark_appearance, on_main, run};
