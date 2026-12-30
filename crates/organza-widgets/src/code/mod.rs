//! Code: its colours, and an editor for it.

pub(crate) mod buffer;
mod editor;
pub(crate) mod highlight;

pub use buffer::CodePlace;
pub use editor::{CodeEditor, CodeOptions};

/// A font of one width that the system comes with.
#[cfg(any(target_os = "macos", target_os = "ios"))]
pub const CODE_FONT: &str = "Menlo";
/// A font of one width that the system comes with.
#[cfg(target_os = "windows")]
pub const CODE_FONT: &str = "Consolas";
/// A font of one width that the system comes with.
#[cfg(not(any(target_os = "macos", target_os = "ios", target_os = "windows")))]
pub const CODE_FONT: &str = "DejaVu Sans Mono";
