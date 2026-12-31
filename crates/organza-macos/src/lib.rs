//! Organza on macOS and iOS: AppKit windows and the screen of a phone, each with a
//! CAMetalLayer, and frames paced by a display link that stops when nothing changes.
//!
//! The renderer, the text and the pictures are the same on both. What has the
//! name of macOS alone is `mac`, with the modules that it opens windows with, and
//! `ios` is the screen of a phone or a tablet. The guide says what a phone does
//! not have yet, in "On iOS".
#![cfg(any(target_os = "macos", target_os = "ios"))]
#![warn(missing_docs)]

#[cfg(target_os = "macos")]
mod access_element;
#[cfg(target_os = "macos")]
mod access_text;
#[cfg(target_os = "macos")]
mod alloc;
mod atlas;
mod bitmap;
mod blocks;
mod blur;
#[cfg(target_os = "macos")]
mod clipboard;
mod coretext;
mod decode;
#[cfg(target_os = "macos")]
mod file_dialog;
#[cfg(target_os = "macos")]
mod files_out;
#[cfg(target_os = "macos")]
mod glass;
#[cfg(target_os = "macos")]
mod headless;
#[cfg(target_os = "ios")]
mod ios;
#[cfg(target_os = "macos")]
mod keys;
mod line_text;
#[cfg(target_os = "macos")]
mod mac;
#[cfg(target_os = "macos")]
mod menu;
#[cfg(target_os = "macos")]
mod notifications;
#[cfg(target_os = "macos")]
mod png;
#[cfg(target_os = "macos")]
mod program;
#[cfg(target_os = "macos")]
#[doc(hidden)]
pub mod reference;
mod renderer;
mod simple_shaper;
#[doc(hidden)]
pub mod sys;
#[cfg(target_os = "macos")]
mod view;
#[cfg(target_os = "macos")]
mod window_buttons;

use organza::{Ui, WindowId};
use organza_shell::queue;

pub use organza::{App, FrameInfo, WindowOptions};

#[cfg(target_os = "macos")]
pub use alloc::PageAlloc;
#[cfg(target_os = "macos")]
pub use clipboard::SystemClipboard;
pub use coretext::CoreText;
#[cfg(target_os = "macos")]
pub use decode::encode_png;
pub use decode::{decode_image, decode_image_covering, decode_image_within};
pub use decode::{load_image, load_image_covering, load_image_within};
#[cfg(target_os = "macos")]
pub use headless::Headless;
#[cfg(target_os = "ios")]
pub use ios::{dark_appearance, run};
#[cfg(target_os = "macos")]
pub use mac::*;
#[cfg(target_os = "macos")]
#[doc(hidden)]
pub use menu::build_bar;
pub use renderer::Renderer;
pub use sys::Retained;
pub use sys::metal::MTLDevice;
pub use sys::quartz::CAMetalLayer;

/// Runs `f` on the main thread with the window's Ui, and wakes the window so
/// the change is drawn. Callable from any thread. Calls from one thread run in
/// order. A call made before the window exists runs once it does, and a call
/// made after the window closed is dropped, unless another one is open by then.
/// Of several windows it is the oldest one that is open: [`on_window`] names one.
pub fn on_main(f: impl FnOnce(&mut Ui) + Send + 'static) {
    queue::push(Box::new(f));
}

/// Runs `f` on the page of `window`, as [`on_main`] does on that of the first
/// one. [`Ui::window_id`] names the window of a page.
pub fn on_window(window: WindowId, f: impl FnOnce(&mut Ui) + Send + 'static) {
    queue::push_to(window, Box::new(f));
}
