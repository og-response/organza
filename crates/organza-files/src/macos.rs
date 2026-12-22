//! What macOS does better than `std`: it reads a folder with the facts of its
//! files in a few calls, tells of changes to the files in one, copies with all
//! that belongs to a file, and has a Trash.
#![allow(unsafe_code)]

mod bulk;
mod copy;
mod events;
mod sys;
mod trash;

pub(crate) use bulk::read;
pub(crate) use copy::{beside, copy, is_unsupported, keeps_attributes, may_change, rename_to_free, set_flags, settle};
pub(crate) use events::Watch;
pub(crate) use sys::{KEPT, LOCKED, UF_HIDDEN};
pub(crate) use trash::trash;
