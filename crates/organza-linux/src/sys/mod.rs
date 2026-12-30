//! Organza's own way to the libraries of a Linux system. Only this and the
//! renderer have `unsafe`. Nothing here comes from another crate.
//!
//! - [`library`]: how a library is loaded and its functions are found.
//! - [`vulkan`]: what the renderer calls.
//! - [`harfbuzz`], [`freetype`] and [`fontconfig`]: what the text calls, behind
//!   types that own what the libraries give, so that the text needs no `unsafe`.
//! - [`pixbuf`]: what decodes pictures, behind such a type too.
//! - `java` and `android`: what a phone has instead of all these but Vulkan.
//!
//! A library is never linked: an app starts on a system that lacks one, and says
//! what is missing.

#[cfg(target_os = "android")]
pub mod android;
#[cfg(not(target_os = "android"))]
pub mod fontconfig;
#[cfg(not(target_os = "android"))]
pub mod freetype;
#[cfg(not(target_os = "android"))]
pub mod harfbuzz;
#[cfg(target_os = "android")]
pub mod java;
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
