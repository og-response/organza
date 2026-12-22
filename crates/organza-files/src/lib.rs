//! Folders for desktop apps: read one, put it in order, and hear of its changes.
//!
//! [`list`] reads a folder into a [`Listing`], which holds 100,000 files in a few
//! megabytes, in the order people expect of names. [`Listing::order`] gives the
//! other orders and a search by name. [`Watch`] says when a folder changed, and
//! [`local_time`] turns the times of files into those on the user's clock.
//!
//! On macOS, `copy`, `rename` and `relocate` never write over a file, and `trash`
//! puts one in the Trash.
//!
//! The crate knows nothing of windows. Reading a folder waits for the disk, so
//! do it on a thread of its own and bring the listing to the page.
//!
//! ```
//! use organza_files::{Sort, SortKey, list};
//!
//! # fn main() -> std::io::Result<()> {
//! let folder = list(".".as_ref(), |file| !file.hidden)?;
//! let newest = Sort { key: SortKey::Modified, descending: true };
//! for index in folder.order(newest, "toml") {
//!     let file = folder.get(index as usize);
//!     println!("{} has {} bytes", file.name, file.size);
//! }
//! # Ok(())
//! # }
//! ```
#![warn(missing_docs)]
#![deny(unsafe_code)]

#[cfg(target_os = "macos")]
mod change;
mod list;
mod listing;
#[cfg(target_os = "macos")]
mod macos;
mod names;
mod order;
#[cfg(target_os = "macos")]
mod original;
mod time;
mod watch;

#[cfg(target_os = "macos")]
pub use change::{Moved, clear_unfinished, copy, relocate, rename, trash};
pub use list::list;
pub use listing::{Entry, Listing, ListingBuilder};
pub use order::{Sort, SortKey};
pub use time::local_time;
pub use watch::Watch;
