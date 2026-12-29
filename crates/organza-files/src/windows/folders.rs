//! The disks and the folders of the user, and opening a file with the program that is for it.

use std::ffi::OsString;
use std::io;
use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};

use super::sys::*;
use crate::{Disk, UserFolder};

pub(crate) fn user_folder(which: UserFolder) -> Option<PathBuf> {
    let id = Guid::new(match which {
        UserFolder::Desktop => 0xb4bfcc3a_db2c_424c_b029_7fe99a87c641,
        UserFolder::Documents => 0xfdd39ad0_238f_46af_adb4_6c85480369c7,
        UserFolder::Downloads => 0x374de290_123f_4565_9164_39c4925e467b,
        UserFolder::Pictures => 0x33e28130_4e1e_4676_835a_98395c3bc3bb,
    });
    let mut path = null_mut();
    // SAFETY: the call writes null, or a text that is taken once, whether it fails or not.
    unsafe {
        let got = ok(SHGetKnownFolderPath(&id, 0, null_mut(), &mut path));
        take_path(path).filter(|_| got.is_ok())
    }
}

pub(crate) fn disks() -> Vec<Disk> {
    let mut old = 0;
    // SAFETY: there is a place for the old mode, which is set again below.
    unsafe { SetThreadErrorMode(SEM_FAILCRITICALERRORS, &mut old) };
    let drives = GetLogicalDrives();
    let disks = (0..26u8).filter(|at| drives >> at & 1 != 0).filter_map(|at| disk(char::from(b'A' + at))).collect();
    // SAFETY: the old mode is not asked for.
    unsafe { SetThreadErrorMode(old, null_mut()) };
    disks
}

/// The disk with a letter. `None` when nothing is in the drive.
fn disk(letter: char) -> Option<Disk> {
    let root = format!("{letter}:\\");
    let text: Vec<u16> = root.encode_utf16().chain([0]).collect();
    // SAFETY: the text ends with a zero.
    let kind = unsafe { GetDriveTypeW(text.as_ptr()) };
    let usual = match kind {
        0 | DRIVE_NO_ROOT => return None,
        // A server that does not answer would be waited for.
        DRIVE_REMOTE => return Some(Disk { name: format!("Network ({letter}:)"), path: root.into() }),
        DRIVE_CDROM => "Disc",
        _ => "Disk",
    };
    let mut name = [0; 261];
    // SAFETY: the text ends with a zero, there is as much room for the name as is said, and nothing else is asked for.
    let found = unsafe {
        let none = null_mut();
        let size = name.len() as u32;
        GetVolumeInformationW(text.as_ptr(), name.as_mut_ptr(), size, none, none, none, none.cast(), 0)
    };
    done(found).ok()?;
    let length = name.iter().position(|&unit| unit == 0).unwrap_or(name.len());
    let name = OsString::from_wide(&name[..length]).to_string_lossy().into_owned();
    let name = if name.is_empty() { usual.into() } else { name };
    Some(Disk { name: format!("{name} ({letter}:)"), path: root.into() })
}

/// Opens each file as a double click does. The system says itself what is wrong, and asks for a program when none is
/// for the file.
pub(crate) fn open(files: &[PathBuf]) -> io::Result<()> {
    let files = files.to_vec();
    with_shell(move || files.iter().try_for_each(|file| open_one(file)))
}

fn open_one(path: &Path) -> io::Result<()> {
    /// The thread ends after the call, so all is to be done when it returns.
    const SEE_MASK_NOASYNC: u32 = 0x100;
    const SW_SHOWNORMAL: i32 = 1;
    let file = wide_plain(path)?;
    let folder = path.parent().map(wide_plain).transpose()?;
    let mut what = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC,
        hwnd: null_mut(),
        lpVerb: null(),
        lpFile: file.as_ptr(),
        lpParameters: null(),
        lpDirectory: folder.as_ref().map_or(null(), |folder| folder.as_ptr()),
        nShow: SW_SHOWNORMAL,
        hInstApp: null_mut(),
        lpIDList: null_mut(),
        lpClass: null(),
        hkeyClass: null_mut(),
        dwHotKey: 0,
        hIcon: null_mut(),
        hProcess: null_mut(),
    };
    // SAFETY: the size is that of the struct, and the paths end with a zero and outlive the call.
    done(unsafe { ShellExecuteExW(&mut what) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_disk_of_the_system_and_the_folders_of_the_user_are_there() {
        let system = std::env::var("SystemDrive").unwrap();
        let disks = disks();
        let own = disks.iter().find(|disk| disk.path == Path::new(&format!("{system}\\"))).expect("its disk");
        assert!(own.name.ends_with(&format!(" ({system})")), "{own:?}");
        assert!(user_folder(UserFolder::Documents).is_some_and(|path| path.is_absolute()));
    }

    #[test]
    fn a_file_that_is_not_there_is_not_opened() {
        // Windows would show a window about it, so only the way to it is tested.
        assert!(wide_plain(Path::new(r"\\?\C:\a b\c.txt")).unwrap().starts_with(&[67, 58, 92, 97]));
        assert_eq!(size_of::<SHELLEXECUTEINFOW>(), if cfg!(target_pointer_width = "64") { 112 } else { 60 });
    }
}
