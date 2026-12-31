//! Organza's own way to Windows: COM, and the part of the system's libraries
//! that the crate uses. Nothing here comes from another crate.
//!
//! - [`com`]: interfaces, the one owning pointer [`Com`], error codes, and COM
//!   objects of Organza's own.
//! - [`faces`]: COM objects of Organza's own that have several interfaces.
//! - [`d3d`]: Direct3D and DXGI.
//! - [`dcomp`]: DirectComposition.
//! - [`dwrite`]: DirectWrite.
//! - [`wic`]: WIC, which decodes pictures, scales them and writes PNG.
//! - [`library`]: functions found at their first call.
//! - [`shell`]: the dialogs that choose files.
//! - [`uia`]: UI Automation, for screen readers.
//! - [`win32`]: windows, messages, input, the clipboard, drag and drop.
//!
//! The rules that keep it sound:
//!
//! - An interface is only ever seen as a reference. It is owned by a [`Com`],
//!   which releases it once.
//! - An interface is neither `Send` nor `Sync`.
//! - A method, its arguments and its answer are written once, in the macro `interface!`,
//!   in the order of the system's header, with the methods the crate does not call
//!   too: a method is found by its place. A test calls into the running system
//!   through every interface that is declared.
//! - A method that returns a struct in C++ takes a pointer to the struct after the
//!   object, and is declared so.
//! - A panic in anything that the system calls ends the process, as a panic never
//!   unwinds through the system's frames: such functions are `extern "system"`.

pub mod com;
pub mod d3d;
pub mod dcomp;
pub mod dwrite;
pub mod faces;
pub mod library;
pub mod shell;
pub mod uia;
pub mod wic;
pub mod win32;

pub use com::{Com, Failed, Guid, HResult, IUnknown, Interface};

/// A window of the system.
pub type Hwnd = *mut core::ffi::c_void;

/// An object of the kernel, such as an event that can be waited for.
pub type Handle = *mut core::ffi::c_void;
