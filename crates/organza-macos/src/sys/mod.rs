//! Organza's own way to macOS and iOS: the Objective-C runtime, and the part of the
//! system frameworks that the crate uses. Nothing here comes from another crate.
//!
//! - [`runtime`]: objects, classes, selectors, autorelease pools, the main-thread token.
//! - [`rc`]: [`Retained`], the one owning pointer, and [`Weak`].
//! - [`message`]: the [`messages!`] macro, which declares every message the crate
//!   sends, and the types that go to a method and come back.
//! - [`subclass`](mod@subclass): the [`subclass!`] macro, which defines a class with state.
//! - [`block`] and [`dispatch`]: a block with a closure, the semaphore and the main queue.
//! - One module for each framework.
//!
//! The rules that keep it sound:
//!
//! - An object is only ever seen as a reference. It is owned by a [`Retained`],
//!   which releases it once. Whether a method's answer is already owned follows
//!   from its selector, by the Objective-C method families, and is not stated by hand.
//! - An object is neither `Send` nor `Sync`. A class that belongs to the main
//!   thread is made only with a [`MainThreadMarker`].
//! - A selector, its arguments and its answer are written once, in [`messages!`],
//!   which makes the Rust function and an entry of a list. A test compares every
//!   entry with what the running system says of that method.
//! - A panic in anything that the system calls ends the process, as a panic never
//!   unwinds through the system's frames. An exception of the system passes through
//!   the Rust frames, and stays the system's to catch or to report.
//!
//! On x86_64 a struct of more than 16 bytes comes back through another entry of
//! the runtime, and `BOOL` is a signed char. Both are in [`message`] and
//! [`runtime`], and nowhere else.

pub mod block;
pub mod dispatch;
pub mod message;
pub mod rc;
pub mod runtime;
pub mod subclass;

#[cfg(target_os = "macos")]
pub mod appkit;
pub mod core_foundation;
pub mod core_graphics;
pub mod core_text;
pub mod foundation;
pub mod geometry;
pub mod image_io;
pub mod metal;
pub mod quartz;
#[cfg(target_os = "ios")]
pub mod uikit;
#[cfg(target_os = "macos")]
pub mod user_notifications;

#[cfg(test)]
pub(crate) mod tests;

pub use crate::{messages, selector, subclass};
pub use rc::{Retained, Weak};
pub use runtime::{MainThreadMarker, Object, Sel, autoreleasepool};
