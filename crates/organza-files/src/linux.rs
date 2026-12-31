//! What Linux does better than `std`: it copies with all that belongs to a file, gives a name only when nothing has
//! it, and tells of changes. The Trash is that of the desktops, as the rules of freedesktop.org say.
#![allow(unsafe_code)]

mod copy;
mod disk;
mod events;
mod folders;
mod sys;
mod trash;

pub(crate) use crate::unix::{Held, disk, id, remove, times};
pub(crate) use crate::walk::{LOOK, beside, copy, keeps_attributes};
pub(crate) use copy::{
    copy_facts, copy_file, copy_link, is_unsupported, make_folder, may_change, may_go, name_copy, open_up,
    rename_to_free, settle,
};
pub(crate) use disk::lanes;
pub(crate) use events::{Running, Watch};
pub(crate) use folders::{disks, open, user_folder};
pub(crate) use trash::{forget, forget_within, trash};

#[cfg(test)]
pub(crate) use copy::tests::{note, set_note};
