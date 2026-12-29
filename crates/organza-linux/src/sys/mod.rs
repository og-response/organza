//! Organza's own way to the libraries of a Linux system. Only this and the
//! renderer have `unsafe`. Nothing here comes from another crate.
//!
//! - [`library`]: how a library is loaded and its functions are found.
//! - [`vulkan`]: what the renderer calls.
//! - [`harfbuzz`], [`freetype`] and [`fontconfig`]: what the text calls, behind
//!   types that own what the libraries give, so that the text needs no `unsafe`.
//! - [`pixbuf`]: what decodes pictures, behind such a type too.
//!
//! A library is never linked: an app starts on a system that lacks one, and says
//! what is missing.

pub mod fontconfig;
pub mod freetype;
pub mod harfbuzz;
pub mod library;
#[cfg(target_os = "linux")]
pub mod memory;
#[cfg(target_os = "linux")]
pub mod pixbuf;
#[cfg(target_os = "linux")]
pub mod poll;
pub mod vulkan;
#[cfg(target_os = "linux")]
pub mod wayland;
#[cfg(target_os = "linux")]
pub mod xcb;
#[cfg(target_os = "linux")]
pub mod xkb;
