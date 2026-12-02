//! Weft without a window: a wgpu renderer that draws a page into pixels, text
//! shaped with the system's fonts, and a headless app that runs its frames.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

mod atlas;
mod headless;
mod renderer;
mod text;

pub use headless::Headless;
pub use renderer::Renderer;
pub use text::Text;
pub use weft::{App, FrameInfo, WindowOptions};
