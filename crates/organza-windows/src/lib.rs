//! Organza on Windows: a Win32 window, a Direct3D renderer and text from
//! DirectWrite's fonts. Everything of the system is called through Organza's own
//! declarations in `sys`; no other crate is linked.
#![cfg(windows)]
#![warn(missing_docs)]

mod access;
mod atlas;
mod border;
mod clipboard;
mod clock;
mod cover;
mod decode;
mod display;
mod file_dialog;
mod files;
mod files_out;
mod glass;
mod headless;
mod icon;
mod ime;
mod keys;
mod messages;
mod notifications;
mod pointer;
mod program;
mod renderer;
#[doc(hidden)]
pub mod sys;
#[cfg(test)]
mod testing;
mod text;
mod theme;
mod window;

pub use decode::{decode_image, decode_image_covering, encode_png, load_image, load_image_covering};
pub use headless::Headless;
pub use organza::{App, FrameInfo, WindowIcon, WindowOptions};
pub use organza_shell::{Edge, KeyName, KeyPress, Modifiers, Shell, Turn, Wheel};
pub use renderer::Renderer;
pub use text::Text;
pub use window::{dark_appearance, on_main, on_window, run};
