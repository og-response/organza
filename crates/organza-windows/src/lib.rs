//! Organza on Windows: a Win32 window, a Direct3D renderer and text from
//! DirectWrite's fonts. Everything of the system is called through Organza's own
//! declarations in `sys`; no other crate is linked.
#![cfg(windows)]
#![warn(missing_docs)]

#[cfg_attr(not(test), expect(dead_code, reason = "the window lends its page to it"))]
mod access;
mod atlas;
mod clipboard;
mod decode;
#[expect(dead_code, reason = "the window shows them for its page")]
mod file_dialog;
mod headless;
mod renderer;
#[doc(hidden)]
pub mod sys;
mod text;
mod window;

pub use decode::{decode_image, encode_png, load_image};
pub use headless::Headless;
pub use organza::{App, FrameInfo, WindowIcon, WindowOptions};
pub use organza_shell::{Edge, KeyName, KeyPress, Modifiers, Shell, Turn, Wheel};
pub use renderer::Renderer;
pub use text::Text;
pub use window::{dark_appearance, on_main, run};
