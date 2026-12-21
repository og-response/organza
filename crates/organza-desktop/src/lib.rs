//! Organza on Windows, Linux and macOS: a wgpu renderer, a window (winit) that
//! runs an app, and a headless app that runs the same frames without one.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod atlas;
mod batch;
mod clipboard;
mod damage;
mod headless;
mod keys;
mod queue;
mod renderer;
mod shell;
mod text;
mod window;
mod words;

pub use headless::Headless;
pub use organza::{App, FrameInfo, WindowIcon, WindowOptions};
pub use renderer::Renderer;
pub use shell::{Edge, KeyName, KeyPress, Modifiers, Shell, Turn, Wheel};
pub use text::Text;
pub use window::{dark_appearance, on_main, run};
