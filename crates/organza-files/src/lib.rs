//! Folders for desktop apps: read one, put it in order, and hear of its changes.
//!
//! [`list`] reads a folder into a [`Listing`], which holds 100,000 files in a few
//! megabytes, in the order people expect of names. [`Listing::order`] gives the
//! other orders and a search by name. [`Watch`] says when a folder changed, and
//! [`local_time`] turns the times of files into those on the user's clock.
//!
//! [`copy`], [`rename`] and [`relocate`] never write over a file, and [`trash`]
//! puts one in the Trash of macOS, the Recycle Bin of Windows or the Trash of the
//! Linux desktops. [`delete`] removes one for good, and follows no link on the way.
//! [`FileId`] tells one file from another. [`disks`] and [`user_folder`] say where to begin, and [`open`]
//! gives a file to its program.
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

#[cfg(any(target_os = "macos", target_os = "linux", windows))]
mod change;
#[cfg(any(target_os = "macos", target_os = "linux", windows))]
mod delete;
#[cfg(any(target_os = "macos", target_os = "linux", windows))]
mod identity;
#[cfg(target_os = "linux")]
mod linux;
mod list;
mod listing;
#[cfg(target_os = "macos")]
mod macos;
mod names;
mod order;
#[cfg(any(target_os = "macos", target_os = "linux", windows))]
mod original;
#[cfg(any(target_os = "macos", target_os = "linux", windows))]
mod places;
mod time;
#[cfg(any(target_os = "macos", target_os = "linux"))]
mod unix;
#[cfg(any(target_os = "linux", windows))]
mod walk;
mod watch;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
use linux as system;
#[cfg(target_os = "macos")]
use macos as system;
#[cfg(windows)]
use windows as system;

#[cfg(any(target_os = "macos", target_os = "linux", windows))]
pub use change::{Moved, clear_unfinished, copy, relocate, rename, trash};
#[cfg(any(target_os = "macos", target_os = "linux", windows))]
pub use delete::delete;
#[cfg(any(target_os = "macos", target_os = "linux", windows))]
pub use identity::FileId;
pub use list::list;
pub use listing::{Entry, Listing, ListingBuilder};
pub use order::{Sort, SortKey};
#[cfg(any(target_os = "macos", target_os = "linux", windows))]
pub use places::{Disk, UserFolder, disks, open, real_path, user_folder};
pub use time::local_time;
pub use watch::Watch;
