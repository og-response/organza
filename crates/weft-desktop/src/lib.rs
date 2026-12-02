//! Weft without a window: a wgpu renderer that draws a page into pixels, and
//! a headless app that runs its frames. Text is not drawn yet.
#![warn(missing_docs)]

mod headless;
mod renderer;

pub use headless::Headless;
pub use renderer::Renderer;
pub use weft::{App, FrameInfo, WindowOptions};
