//! What macOS does better than `std`: it reads a folder with the facts of its
//! files in a few calls, and it tells of changes to the files in one.
#![allow(unsafe_code)]

mod bulk;
mod events;
mod sys;

pub(crate) use bulk::read;
pub(crate) use events::Watch;
pub(crate) use sys::UF_HIDDEN;
