//! Organza's own way to the libraries of a Linux system. Only this and the
//! renderer have `unsafe`. Nothing here comes from another crate.
//!
//! - [`library`]: functions found at their first call.
//! - [`vulkan`]: what the renderer calls.
//!
//! A library is never linked: an app starts on a system that lacks one, and says
//! what is missing.

pub mod library;
pub mod vulkan;
