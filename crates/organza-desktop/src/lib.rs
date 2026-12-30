//! Organza on Windows, Linux and macOS: a window that runs an app, and a
//! headless app that runs the same frames without one. It is the crate of the
//! system, which calls the system itself: `organza-windows`, `organza-linux`
//! or `organza-macos`.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

#[cfg(not(any(windows, target_os = "linux", target_os = "macos")))]
compile_error!("Organza has windows on Windows, Linux and macOS");

pub use organza::{App, FrameInfo, WindowIcon, WindowOptions};
#[cfg(target_os = "linux")]
pub use organza_linux::{Headless, Renderer, Text, dark_appearance, load_image_covering, on_main, on_window, run};
#[cfg(target_os = "macos")]
pub use organza_macos::{
    CoreText as Text, Headless, Renderer, dark_appearance, load_image_covering, on_main, on_window, run,
};
pub use organza_shell::{Edge, KeyName, KeyPress, Modifiers, Shell, Turn, Wheel};
#[cfg(windows)]
pub use organza_windows::{Headless, Renderer, Text, dark_appearance, load_image_covering, on_main, on_window, run};
