//! Organza's own way to the libraries of a Linux system, and the only place of
//! this crate with `unsafe`. Nothing here comes from another crate.
//!
//! - [`library`]: functions found at their first call.
//!
//! A library is never linked: an app starts on a system that lacks one, and says
//! what is missing.

pub mod library;
