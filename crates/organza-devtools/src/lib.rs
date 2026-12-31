//! Tools for the one who writes an app. [`run`] opens the window as `organza_desktop::run` does, and in a debug build
//! the app can be looked into and driven as well:
//!
//! - F12, or Control-Shift-I (Command-Shift-I on macOS), opens the inspector: the tree of the page's nodes, with the
//!   place, style and role of each, and a button to pick one on the page.
//! - The program `organza-mcp` of this crate lets an AI agent use the running app: it reads the page as a screen reader
//!   does, clicks, types, presses keys, and takes pictures. It speaks the Model Context Protocol, which agents know.
//!
//! ```no_run
//! use organza::{WindowOptions, text};
//!
//! organza_devtools::run(WindowOptions::default(), |ui| {
//!     ui.append(ui.root(), text("Hello"));
//!     Box::new(())
//! })
//! ```
//!
//! An app is driven only by the program that started it, over its standard input and output. It opens no port. A
//! release build has none of this: there [`run`] is `organza_desktop::run`.
#![forbid(unsafe_code)]
#![warn(missing_docs)]

use organza::{App, Ui, WindowOptions};

// The tools are in debug builds for a desktop. The program `organza-mcp` is in all of them, and needs few of these.
#[cfg(all(debug_assertions, any(windows, target_os = "linux", target_os = "macos")))]
mod base64;
#[cfg(all(debug_assertions, any(windows, target_os = "linux", target_os = "macos")))]
mod drive;
#[cfg(all(debug_assertions, any(windows, target_os = "linux", target_os = "macos")))]
mod inspector;
#[cfg_attr(not(debug_assertions), allow(dead_code))]
mod json;
#[cfg(all(debug_assertions, any(windows, target_os = "linux", target_os = "macos")))]
mod live;
#[doc(hidden)]
pub mod mcp;
#[cfg(all(debug_assertions, any(windows, target_os = "linux", target_os = "macos")))]
mod page;
#[cfg(all(debug_assertions, any(windows, target_os = "linux", target_os = "macos")))]
mod png;
mod wire;

/// Opens the window and runs the application until it closes, as `organza_desktop::run` does. In a debug build on
/// Windows, Linux and macOS it has the inspector, and `organza-mcp` can drive it.
pub fn run(options: WindowOptions, build: impl FnOnce(&mut Ui) -> Box<dyn App>) -> ! {
    #[cfg(all(debug_assertions, any(windows, target_os = "linux", target_os = "macos")))]
    live::run(options, build);
    #[cfg(not(all(debug_assertions, any(windows, target_os = "linux", target_os = "macos"))))]
    organza_desktop::run(options, build)
}
