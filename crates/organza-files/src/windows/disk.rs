//! How many files at a time suit the disks of a copy.

use std::ffi::{OsString, c_void};
use std::fs::File;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::AsRawHandle;
use std::path::Path;
use std::ptr::null_mut;

use super::sys::*;

/// Most of the time of a small file goes to the checks of the system and of the virus scanner, one after the other. Side
/// by side they take a part of it.
const LANES: usize = 8;

/// How many small files are copied at a time: several where no disk has a head to move, as that would go back and forth.
pub(crate) fn lanes(from: &Path, to: &Path) -> usize {
    if let Ok(lanes) = std::env::var("L") { return lanes.parse().unwrap(); }
    if is_quick_anywhere(from) && is_quick_anywhere(to) { LANES } else { 1 }
}

/// Whether the disk of `path` reads one place as soon as another. A disk on the network waits for its answers, and one
/// that does not say is taken for one with a head.
fn is_quick_anywhere(path: &Path) -> bool {
    let Some(root) = root(path) else { return false };
    // SAFETY: the root ends with a zero.
    let is_remote = unsafe { GetDriveTypeW(root.as_ptr()) } == DRIVE_REMOTE;
    is_remote || has_head(&root) == Some(false)
}

/// The folder where the disk of `path` begins, with a zero at its end. The path itself need not be there.
fn root(path: &Path) -> Option<Vec<u16>> {
    let path = wide(path).ok()?;
    let mut root = vec![0; path.len() + 1];
    // SAFETY: the path ends with a zero, and there is room for as much as is said.
    done(unsafe { GetVolumePathNameW(path.as_ptr(), root.as_mut_ptr(), root.len() as u32) }).ok()?;
    let end = root.iter().position(|&letter| letter == 0)?;
    root.truncate(end + 1);
    Some(root)
}

fn has_head(root: &[u16]) -> Option<bool> {
    let mut name = [0; 64];
    // SAFETY: the root ends with a zero, and there is room for as much as is said.
    done(unsafe { GetVolumeNameForVolumeMountPointW(root.as_ptr(), name.as_mut_ptr(), name.len() as u32) }).ok()?;
    let end = name.iter().position(|&letter| letter == 0)?;
    // With the last `\\` it would be the folder at the root and not the disk.
    let disk = File::options().access_mode(0).open(OsString::from_wide(&name[..end - 1])).ok()?;
    let question = STORAGE_PROPERTY_QUERY {
        PropertyId: STORAGE_DEVICE_SEEK_PENALTY_PROPERTY,
        QueryType: PROPERTY_STANDARD_QUERY,
        AdditionalParameters: [0],
    };
    let (mut answer, mut size) = (DEVICE_SEEK_PENALTY_DESCRIPTOR::default(), 0);
    let room = size_of::<DEVICE_SEEK_PENALTY_DESCRIPTOR>() as u32;
    // SAFETY: the disk is open, and the question and the answer are as long as the call is told.
    done(unsafe {
        DeviceIoControl(
            disk.as_raw_handle(),
            IOCTL_STORAGE_QUERY_PROPERTY,
            (&raw const question).cast::<c_void>(),
            size_of::<STORAGE_PROPERTY_QUERY>() as u32,
            (&raw mut answer).cast::<c_void>(),
            room,
            &mut size,
            null_mut(),
        )
    })
    .ok()?;
    (size >= room).then_some(answer.IncursSeekPenalty != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_disk_that_cannot_be_asked_takes_one_file_at_a_time() {
        let here = std::env::temp_dir();
        let nowhere = Path::new(r"\\?\Volume{00000000-0000-0000-0000-000000000000}\x");
        assert_eq!((lanes(&here, nowhere), lanes(nowhere, &here)), (1, 1));
    }

    #[test]
    fn a_folder_that_is_not_there_yet_is_on_the_disk_of_the_one_above() {
        let here = std::env::temp_dir();
        assert_eq!(root(&here.join("not yet").join("in")), root(&here));
        assert!(matches!(lanes(&here, &here.join("not yet")), 1 | LANES));
    }
}
