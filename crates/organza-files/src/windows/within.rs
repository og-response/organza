//! What is done in a folder that is held open. A name in it is looked up in that very folder, whatever has the path of
//! the folder by now, and a link is never followed.

use std::ffi::{OsStr, OsString, c_void};
use std::fs::File;
use std::io;
use std::mem::{offset_of, size_of};
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::os::windows::fs::OpenOptionsExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::path::Path;
use std::ptr::{null, null_mut};

use super::sys::*;

/// A folder that is open.
pub(crate) struct Held(File);

impl Held {
    /// Opens the folder at `path`, also through a link.
    pub fn at(path: &Path) -> io::Result<Held> {
        let mut how = File::options();
        how.access_mode(FILE_READ_ATTRIBUTES).share_mode(FILE_SHARE_ALL).custom_flags(FILE_FLAG_BACKUP_SEMANTICS);
        how.open(path).map(Held)
    }

    /// Opens a folder in this one to read it. `None` when the name is that of a file or of a link.
    pub fn open(&self, name: &OsStr) -> io::Result<Option<Held>> {
        let folder = match self.file(name, FILE_LIST_DIRECTORY | FILE_READ_ATTRIBUTES, FILE_DIRECTORY_FILE) {
            Err(error) if error.raw_os_error() == Some(ERROR_DIRECTORY) => return Ok(None),
            folder => folder?,
        };
        let mut facts = [0_u32; 2];
        // SAFETY: the folder is open, and there is room for the attributes and the tag.
        done(unsafe {
            GetFileInformationByHandleEx(
                folder.as_raw_handle(),
                FILE_ATTRIBUTE_TAG_INFO_CLASS,
                facts.as_mut_ptr().cast(),
                size_of_val(&facts) as u32,
            )
        })?;
        // A folder that a cloud keeps has a tag too, and is no link.
        let is_link = facts[0] & FILE_ATTRIBUTE_REPARSE_POINT != 0 && facts[1] & NAME_SURROGATE != 0;
        Ok((!is_link).then_some(Held(folder)))
    }

    /// Another disk stands in a folder as a link, so what is no link is on the disk of its folder.
    pub fn disk(&self) -> io::Result<u64> {
        Ok(0)
    }

    /// The names in the folder, each with whether it may be that of a folder.
    pub fn names(&self) -> io::Result<Vec<(OsString, bool)>> {
        // Of numbers with 8 bytes, since the entries begin where such a one can.
        let mut buffer = vec![0_u64; 1 << 13];
        let size = size_of_val(&buffer[..]);
        let mut names = Vec::new();
        loop {
            // SAFETY: the folder is open for reading, and there is room for as much as is said.
            let read = done(unsafe {
                GetFileInformationByHandleEx(
                    self.0.as_raw_handle(),
                    FILE_FULL_DIR_INFO_CLASS,
                    buffer.as_mut_ptr().cast(),
                    size as u32,
                )
            });
            match read {
                Err(error) if error.raw_os_error() == Some(ERROR_NO_MORE_FILES) => return Ok(names),
                read => read?,
            }
            let mut at = 0;
            loop {
                // SAFETY: the system wrote whole entries into the buffer, each where the one before it says, and the
                // letters of the name right after the entry.
                let (entry, name) = unsafe {
                    let entry = buffer.as_ptr().byte_add(at).cast::<FILE_FULL_DIR_INFO>();
                    let letters = entry.byte_add(offset_of!(FILE_FULL_DIR_INFO, FileName)).cast::<u16>();
                    let entry = entry.read();
                    (entry, std::slice::from_raw_parts(letters, entry.FileNameLength as usize / 2))
                };
                let name = OsString::from_wide(name);
                if name != "." && name != ".." {
                    names.push((name, entry.FileAttributes & FILE_ATTRIBUTE_DIRECTORY != 0));
                }
                if entry.NextEntryOffset == 0 {
                    break;
                }
                at += entry.NextEntryOffset as usize;
            }
        }
    }

    /// Removes the file, the link or the empty folder of that name.
    pub fn remove(&self, name: &OsStr, _folder: bool) -> io::Result<()> {
        let file = self.file(name, DELETE | FILE_READ_ATTRIBUTES, 0)?;
        match set(&file, FILE_DISPOSITION_INFO_EX_CLASS, &FILE_DISPOSITION_DELETE_AT_ONCE) {
            Err(error)
                if matches!(
                    error.raw_os_error(),
                    Some(ERROR_INVALID_FUNCTION | ERROR_NOT_SUPPORTED | ERROR_INVALID_PARAMETER)
                ) =>
            {
                self.remove_when_closed(name, &file)
            }
            removed => removed,
        }
    }

    /// Removes a file on a disk that knows only the older way, such as one with FAT. There a file that is marked as
    /// read-only does not go.
    fn remove_when_closed(&self, name: &OsStr, file: &File) -> io::Result<()> {
        let removed = set(file, FILE_DISPOSITION_INFO_CLASS, &1_u8);
        let attributes = attributes(file)?;
        if removed.is_ok() || attributes & FILE_ATTRIBUTE_READONLY == 0 {
            return removed;
        }
        let marked = self.file(name, FILE_WRITE_ATTRIBUTES, 0)?;
        set_attributes(&marked, attributes & !FILE_ATTRIBUTE_READONLY)?;
        let removed = set(file, FILE_DISPOSITION_INFO_CLASS, &1_u8);
        if removed.is_err() {
            let _ = set_attributes(&marked, attributes);
        }
        removed
    }

    /// Opens what has that name in the folder, and not what it leads to when it is a link.
    fn file(&self, name: &OsStr, access: u32, how: u32) -> io::Result<File> {
        let name: Vec<u16> = name.encode_wide().collect();
        let length = u16::try_from(size_of_val(&name[..])).map_err(|_| io::ErrorKind::InvalidFilename)?;
        let name = UNICODE_STRING { Length: length, MaximumLength: length, Buffer: name.as_ptr() };
        let which = OBJECT_ATTRIBUTES {
            Length: size_of::<OBJECT_ATTRIBUTES>() as u32,
            RootDirectory: self.0.as_raw_handle(),
            ObjectName: &name,
            Attributes: OBJ_CASE_INSENSITIVE | OBJ_DONT_REPARSE,
            SecurityDescriptor: null(),
            SecurityQualityOfService: null(),
        };
        let (mut file, mut status) = (null_mut(), [0; 2]);
        // SAFETY: the folder is open, and the name and all that points to it live until the call is over.
        let answer = unsafe {
            NtCreateFile(
                &mut file,
                access | SYNCHRONIZE,
                &which,
                &mut status,
                null(),
                0,
                FILE_SHARE_ALL,
                FILE_OPEN,
                how | FILE_OPEN_REPARSE_POINT | FILE_SYNCHRONOUS_IO_NONALERT,
                null(),
                0,
            )
        };
        if answer < 0 {
            return Err(io::Error::from_raw_os_error(RtlNtStatusToDosError(answer) as i32));
        }
        // SAFETY: the handle is that of the file that was just opened, and nothing else has it.
        Ok(unsafe { File::from_raw_handle(file) })
    }
}

fn attributes(file: &File) -> io::Result<u32> {
    let mut facts = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the file is open, and there is room for the facts.
    done(unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut facts) })?;
    Ok(facts.dwFileAttributes)
}

/// Sets the attributes and leaves the times, which are zero here.
fn set_attributes(file: &File, attributes: u32) -> io::Result<()> {
    let attributes = if attributes == 0 { FILE_ATTRIBUTE_NORMAL } else { attributes };
    set(file, FILE_BASIC_INFO_CLASS, &FILE_BASIC_INFO { FileAttributes: attributes, ..Default::default() })
}

/// Sets a fact of a file. The number `class` is that of the facts that `T` is.
fn set<T>(file: &File, class: i32, facts: &T) -> io::Result<()> {
    let facts: *const c_void = std::ptr::from_ref(facts).cast();
    // SAFETY: the file is open, and the facts are as long as is said.
    done(unsafe { SetFileInformationByHandle(file.as_raw_handle(), class, facts, size_of::<T>() as u32) })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;
    use crate::list::tests::Scratch;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn DeviceIoControl(
            file: Handle,
            what: u32,
            from: *const c_void,
            from_size: u32,
            to: *mut c_void,
            to_size: u32,
            written: *mut u32,
            later: *mut c_void,
        ) -> i32;
    }

    /// Makes a link to `to` of the empty folder `at` itself, which the system allows while others have it open.
    fn turn_into_link(at: &Path, to: &Path) {
        const FSCTL_SET_REPARSE_POINT: u32 = 0x9_00a4;
        const IO_REPARSE_TAG_MOUNT_POINT: u32 = 0xa000_0003;
        let there: Vec<u16> = format!(r"\??\{}", to.display()).encode_utf16().collect();
        let length = there.len() as u16 * 2;
        // The places and the lengths of the path and of the one to show, which is empty, and both with a zero.
        let names = [0, length, length + 2, 0];
        let data: Vec<u16> = names.into_iter().chain(there).chain([0, 0]).collect();
        let tag = [IO_REPARSE_TAG_MOUNT_POINT as u16, (IO_REPARSE_TAG_MOUNT_POINT >> 16) as u16];
        let all: Vec<u16> = tag.into_iter().chain([data.len() as u16 * 2, 0]).chain(data).collect();
        let folder = File::options()
            .access_mode(FILE_WRITE_ATTRIBUTES)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(at)
            .unwrap();
        let (size, mut written) = (size_of_val(&all[..]) as u32, 0);
        // SAFETY: the folder is open, and the data is as long as is said.
        done(unsafe {
            DeviceIoControl(
                folder.as_raw_handle(),
                FSCTL_SET_REPARSE_POINT,
                all.as_ptr().cast(),
                size,
                null_mut(),
                0,
                &mut written,
                null_mut(),
            )
        })
        .unwrap();
    }

    #[test]
    fn an_open_folder_that_becomes_a_link_leads_nowhere() {
        let dir = Scratch::new();
        fs::create_dir(dir.0.join("far")).unwrap();
        fs::create_dir(dir.0.join("near")).unwrap();
        dir.write("far/a", "text");
        let near = Held::at(&dir.0).unwrap().open("near".as_ref()).unwrap().unwrap();
        turn_into_link(&dir.0.join("near"), &dir.0.join("far"));
        assert!(dir.0.join("near/a").exists(), "a path is led on");
        assert!(near.remove("a".as_ref(), false).is_err());
        assert_eq!(near.names().unwrap(), []);
        assert!(dir.0.join("far/a").exists());
    }

    #[test]
    fn a_file_that_is_marked_as_read_only_goes_from_every_disk() {
        let dir = Scratch::new();
        let folder = Held::at(&dir.0).unwrap();
        for (name, is_old_disk) in [("a", false), ("b", true)] {
            let path = dir.0.join(name);
            dir.write(name, "text");
            let mut marked = fs::metadata(&path).unwrap().permissions();
            marked.set_readonly(true);
            fs::set_permissions(&path, marked).unwrap();
            if is_old_disk {
                let file = folder.file(name.as_ref(), DELETE | FILE_READ_ATTRIBUTES, 0).unwrap();
                folder.remove_when_closed(name.as_ref(), &file).unwrap();
            } else {
                folder.remove(name.as_ref(), false).unwrap();
            }
            assert!(fs::symlink_metadata(&path).is_err(), "{name}");
        }
        // A folder with something in it does not go, and keeps its mark.
        fs::create_dir(dir.0.join("c")).unwrap();
        dir.write("c/d", "text");
        let file = folder.file("c".as_ref(), DELETE | FILE_READ_ATTRIBUTES, 0).unwrap();
        set_attributes(&folder.file("c".as_ref(), FILE_WRITE_ATTRIBUTES, 0).unwrap(), FILE_ATTRIBUTE_READONLY).unwrap();
        assert!(folder.remove_when_closed("c".as_ref(), &file).is_err());
        assert_ne!(attributes(&file).unwrap() & FILE_ATTRIBUTE_READONLY, 0);
    }
}
