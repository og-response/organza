//! What macOS does better than `std`: it reads a folder with the facts of its
//! files in a few calls, tells of changes to the files in one, copies with all
//! that belongs to a file, and has a Trash.
#![allow(unsafe_code)]

mod bulk;
mod copy;
mod events;
mod folders;
mod sys;
mod trash;

pub(crate) use crate::unix::{Held, disk, id, remove, times};
pub(crate) use bulk::read;
pub(crate) use copy::{
    beside, copy, is_unsupported, keeps_attributes, may_change, may_go, name_copy, open_up, rename_to_free, settle,
};
pub(crate) use events::Watch;
pub(crate) use folders::{disks, open, user_folder};
pub(crate) use sys::UF_HIDDEN;
pub(crate) use trash::{forget, forget_within, trash};

/// Where the Finder writes how a folder looks.
pub(crate) const LOOK: &str = ".DS_Store";

#[cfg(test)]
pub(crate) use copy::set_flags;
#[cfg(test)]
pub(crate) use sys::LOCKED;
