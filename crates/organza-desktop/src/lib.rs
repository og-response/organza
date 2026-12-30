//! Organza on Windows, Linux and macOS: a window that runs an app, and a
//! headless app that runs the same frames without one. It is the crate of the
//! system, which calls the system itself: `organza-windows`, `organza-linux`
//! or `organza-macos`. Built for `wasm32-wasip1`, the same app runs in a
//! browser, by `organza-web`, and built for a phone or a tablet it fills the
//! screen there: by `organza-macos` on iOS, and by `organza-linux` on
//! Android. There is no headless app on these.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

#[cfg(not(any(
    windows,
    target_os = "linux",
    target_os = "android",
    target_os = "macos",
    target_os = "ios",
    target_os = "wasi"
)))]
compile_error!(
    "Organza has windows on Windows, Linux and macOS, a screen on iOS and Android, and a page in a browser for \
     wasm32-wasip1"
);

pub use organza::{App, FrameInfo, WindowIcon, WindowOptions};
#[cfg(target_os = "linux")]
pub use organza_linux::{Headless, Renderer, Text, dark_appearance, load_image_covering, on_main, on_window, run};
#[cfg(target_os = "android")]
pub use organza_linux::{dark_appearance, load_image_covering, on_main, on_window, run};
#[cfg(target_os = "macos")]
pub use organza_macos::{
    CoreText as Text, Headless, Renderer, dark_appearance, load_image_covering, on_main, on_window, run,
};
#[cfg(target_os = "ios")]
pub use organza_macos::{dark_appearance, load_image_covering, on_main, on_window, run};
pub use organza_shell::{Edge, KeyName, KeyPress, Modifiers, Shell, Turn, Wheel};
#[cfg(target_os = "wasi")]
pub use organza_web::{dark_appearance, load_image_covering, on_main, on_window, run};
#[cfg(windows)]
pub use organza_windows::{Headless, Renderer, Text, dark_appearance, load_image_covering, on_main, on_window, run};
