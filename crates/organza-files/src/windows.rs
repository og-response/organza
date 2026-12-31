//! What Windows does better than `std`: it copies with all that belongs to a file and says how far it is, gives a name
//! only when nothing has it, tells of changes, and has a Recycle Bin.
#![allow(unsafe_code)]

mod copy;
mod disk;
mod events;
mod folders;
mod sys;
mod time;
mod trash;
mod within;

pub(crate) use crate::walk::{LOOK, beside, copy, keeps_attributes};
pub(crate) use copy::{
    copy_facts, copy_file, copy_link, disk, id, is_unsupported, make_folder, may_change, may_go, name_copy, open_up,
    remove, rename_to_free, settle, times,
};
pub(crate) use disk::lanes;
pub(crate) use events::{Running, Watch};
pub(crate) use folders::{disks, open, user_folder};
pub(crate) use time::offset;
pub(crate) use trash::{forget, forget_within, trash};
pub(crate) use within::Held;
