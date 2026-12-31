//! The functions and the numbers of Windows that the crate uses, by the names and with the numbers of the SDK's
//! headers. Nothing here comes from another crate.
// The names are those of the documentation of Windows.
#![allow(clippy::upper_case_acronyms)]

use std::ffi::{OsString, c_void};
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

pub(super) type Handle = *mut c_void;

/// The name of a class, an interface or a folder.
#[repr(C)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Guid(u32, u16, u16, [u8; 8]);

impl Guid {
    /// The id written `{00112233-4455-6677-8899-aabbccddeeff}`, as the number `0x00112233_4455_6677_8899_aabbccddeeff`.
    pub const fn new(id: u128) -> Guid {
        Guid((id >> 96) as u32, (id >> 80) as u16, (id >> 64) as u16, (id as u64).to_be_bytes())
    }
}

pub(super) const FILE_READ_ATTRIBUTES: u32 = 0x80;
pub(super) const FILE_WRITE_ATTRIBUTES: u32 = 0x100;
pub(super) const DELETE: u32 = 0x1_0000;
pub(super) const FILE_LIST_DIRECTORY: u32 = 0x1;
pub(super) const SYNCHRONIZE: u32 = 0x10_0000;
/// Opens folders too.
pub(super) const FILE_FLAG_BACKUP_SEMANTICS: u32 = 0x0200_0000;
/// Opens a link itself, and not what it leads to.
pub(super) const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
/// Others may read, write and remove the file meanwhile.
pub(super) const FILE_SHARE_ALL: u32 = 7;
pub(super) const COPY_FILE_FAIL_IF_EXISTS: u32 = 1;
pub(super) const PROGRESS_CONTINUE: u32 = 0;
pub(super) const PROGRESS_CANCEL: u32 = 1;

pub(super) const INVALID_HANDLE: Handle = -1_isize as Handle;
pub(super) const FILE_NOTIFY_CHANGE_FILE_NAME: u32 = 0x1;
pub(super) const FILE_NOTIFY_CHANGE_DIR_NAME: u32 = 0x2;
pub(super) const FILE_NOTIFY_CHANGE_ATTRIBUTES: u32 = 0x4;
pub(super) const FILE_NOTIFY_CHANGE_SIZE: u32 = 0x8;
pub(super) const FILE_NOTIFY_CHANGE_LAST_WRITE: u32 = 0x10;
pub(super) const WAIT_TIMEOUT: u32 = 258;
pub(super) const INFINITE: u32 = u32::MAX;

pub(super) const DRIVE_NO_ROOT: u32 = 1;
pub(super) const DRIVE_REMOTE: u32 = 4;
pub(super) const DRIVE_CDROM: u32 = 5;
/// No window asks for a disk where there is none.
pub(super) const SEM_FAILCRITICALERRORS: u32 = 1;

pub(super) const COINIT_APARTMENTTHREADED: u32 = 0x2;
pub(super) const COINIT_DISABLE_OLE1DDE: u32 = 0x4;
pub(super) const CLSCTX_ALL: u32 = 0x17;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(super) struct FILETIME {
    pub low: u32,
    pub high: u32,
}

/// The year, the month, the day of the week, the day, the hour, the minute, the second and the milliseconds.
#[repr(C)]
#[derive(Default)]
pub(super) struct SYSTEMTIME(pub [u16; 8]);

#[repr(C)]
#[derive(Default)]
#[allow(non_snake_case)]
pub(super) struct BY_HANDLE_FILE_INFORMATION {
    pub dwFileAttributes: u32,
    pub ftCreationTime: FILETIME,
    pub ftLastAccessTime: FILETIME,
    pub ftLastWriteTime: FILETIME,
    pub dwVolumeSerialNumber: u32,
    pub nFileSizeHigh: u32,
    pub nFileSizeLow: u32,
    pub nNumberOfLinks: u32,
    pub nFileIndexHigh: u32,
    pub nFileIndexLow: u32,
}

pub(super) const FILE_ATTRIBUTE_READONLY: u32 = 0x1;
pub(super) const FILE_ATTRIBUTE_DIRECTORY: u32 = 0x10;
/// Has no other attribute.
pub(super) const FILE_ATTRIBUTE_NORMAL: u32 = 0x80;
pub(super) const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x400;
/// The bit of the tag of a reparse point that says that it stands for another file, as links do.
pub(super) const NAME_SURROGATE: u32 = 0x2000_0000;

/// The ways to open a file of `NtCreateFile`: only one that is there, only a folder, the link itself, and with calls
/// that wait until they are done.
pub(super) const FILE_OPEN: u32 = 1;
pub(super) const FILE_DIRECTORY_FILE: u32 = 0x1;
pub(super) const FILE_SYNCHRONOUS_IO_NONALERT: u32 = 0x20;
pub(super) const FILE_OPEN_REPARSE_POINT: u32 = 0x20_0000;
/// "a" is "A" too, and the way to the file goes through no link.
pub(super) const OBJ_CASE_INSENSITIVE: u32 = 0x40;
pub(super) const OBJ_DONT_REPARSE: u32 = 0x1000;

/// The name goes at once, also from a file that is open elsewhere, and one that is marked as read-only goes too.
pub(super) const FILE_DISPOSITION_DELETE_AT_ONCE: u32 = 0x1 | 0x2 | 0x10;

/// The errors of a disk that cannot do what is asked, in three words, of a folder that has been read to its end, and
/// of a name that is no folder.
pub(super) const ERROR_INVALID_FUNCTION: i32 = 1;
pub(super) const ERROR_NO_MORE_FILES: i32 = 18;
pub(super) const ERROR_NOT_SUPPORTED: i32 = 50;
pub(super) const ERROR_INVALID_PARAMETER: i32 = 87;
pub(super) const ERROR_DIRECTORY: i32 = 267;

/// The numbers of the facts of a file: the struct below, whether it goes when it is closed, its attributes with the tag
/// of a reparse point, the names in a folder, and how it goes.
pub(super) const FILE_BASIC_INFO_CLASS: i32 = 0;
pub(super) const FILE_DISPOSITION_INFO_CLASS: i32 = 4;
pub(super) const FILE_ATTRIBUTE_TAG_INFO_CLASS: i32 = 9;
pub(super) const FILE_FULL_DIR_INFO_CLASS: i32 = 14;
pub(super) const FILE_DISPOSITION_INFO_EX_CLASS: i32 = 21;

/// Asks a disk about itself, and the question whether it is slower when it goes from place to place.
pub(super) const IOCTL_STORAGE_QUERY_PROPERTY: u32 = 0x2D_1400;
pub(super) const STORAGE_DEVICE_SEEK_PENALTY_PROPERTY: i32 = 7;
pub(super) const PROPERTY_STANDARD_QUERY: i32 = 0;

#[repr(C)]
#[allow(non_snake_case)]
pub(super) struct STORAGE_PROPERTY_QUERY {
    pub PropertyId: i32,
    pub QueryType: i32,
    pub AdditionalParameters: [u8; 1],
}

#[repr(C)]
#[derive(Default)]
#[allow(non_snake_case)]
pub(super) struct DEVICE_SEEK_PENALTY_DESCRIPTOR {
    pub Version: u32,
    pub Size: u32,
    pub IncursSeekPenalty: u8,
}

#[repr(C)]
#[derive(Default)]
#[allow(non_snake_case)]
pub(super) struct FILE_BASIC_INFO {
    pub CreationTime: i64,
    pub LastAccessTime: i64,
    pub LastWriteTime: i64,
    pub ChangeTime: i64,
    pub FileAttributes: u32,
}

/// A name in a folder, up to its letters, which follow. The next one is so many bytes after this one, or there is none.
#[repr(C)]
#[derive(Clone, Copy)]
#[allow(non_snake_case)]
pub(super) struct FILE_FULL_DIR_INFO {
    pub NextEntryOffset: u32,
    pub FileIndex: u32,
    pub TimesAndSizes: [i64; 6],
    pub FileAttributes: u32,
    pub FileNameLength: u32,
    pub EaSize: u32,
    pub FileName: [u16; 0],
}

/// A text of the kernel, with its lengths in bytes.
#[repr(C)]
#[allow(non_snake_case)]
pub(super) struct UNICODE_STRING {
    pub Length: u16,
    pub MaximumLength: u16,
    pub Buffer: *const u16,
}

/// Which file is meant: the name, and the open folder that it is in.
#[repr(C)]
#[allow(non_snake_case)]
pub(super) struct OBJECT_ATTRIBUTES {
    pub Length: u32,
    pub RootDirectory: Handle,
    pub ObjectName: *const UNICODE_STRING,
    pub Attributes: u32,
    pub SecurityDescriptor: *const c_void,
    pub SecurityQualityOfService: *const c_void,
}

#[repr(C)]
#[allow(non_snake_case)]
pub(super) struct SHELLEXECUTEINFOW {
    pub cbSize: u32,
    pub fMask: u32,
    pub hwnd: Handle,
    pub lpVerb: *const u16,
    pub lpFile: *const u16,
    pub lpParameters: *const u16,
    pub lpDirectory: *const u16,
    pub nShow: i32,
    pub hInstApp: Handle,
    pub lpIDList: *mut c_void,
    pub lpClass: *const u16,
    pub hkeyClass: Handle,
    pub dwHotKey: u32,
    pub hIcon: Handle,
    pub hProcess: Handle,
}

/// Is told how a copy goes: all bytes, those that are there, the same of the stream, its number, why, and both files.
pub(super) type Progress = unsafe extern "system" fn(i64, i64, i64, i64, u32, u32, Handle, Handle, *mut c_void) -> u32;

#[link(name = "kernel32")]
unsafe extern "system" {
    pub(super) fn CopyFileExW(
        from: *const u16,
        to: *const u16,
        progress: Option<Progress>,
        data: *mut c_void,
        cancel: *mut i32,
        flags: u32,
    ) -> i32;
    pub(super) fn MoveFileExW(from: *const u16, to: *const u16, flags: u32) -> i32;
    pub(super) fn CreateDirectoryExW(like: *const u16, new: *const u16, security: *const c_void) -> i32;
    pub(super) fn GetFileInformationByHandle(file: Handle, facts: *mut BY_HANDLE_FILE_INFORMATION) -> i32;
    pub(super) fn GetFileInformationByHandleEx(file: Handle, class: i32, facts: *mut c_void, size: u32) -> i32;
    pub(super) fn SetFileInformationByHandle(file: Handle, class: i32, facts: *const c_void, size: u32) -> i32;
    pub(super) fn FindFirstChangeNotificationW(folder: *const u16, below: i32, what: u32) -> Handle;
    pub(super) fn FindNextChangeNotification(changes: Handle) -> i32;
    pub(super) fn FindCloseChangeNotification(changes: Handle) -> i32;
    pub(super) fn CreateEventW(security: *const c_void, manual: i32, set: i32, name: *const u16) -> Handle;
    pub(super) fn SetEvent(event: Handle) -> i32;
    pub(super) fn WaitForMultipleObjects(count: u32, handles: *const Handle, all: i32, milliseconds: u32) -> u32;
    pub(super) safe fn GetLogicalDrives() -> u32;
    pub(super) fn GetDriveTypeW(root: *const u16) -> u32;
    pub(super) fn GetVolumePathNameW(path: *const u16, root: *mut u16, room: u32) -> i32;
    pub(super) fn GetVolumeNameForVolumeMountPointW(root: *const u16, name: *mut u16, room: u32) -> i32;
    pub(super) fn DeviceIoControl(
        device: Handle,
        what: u32,
        question: *const c_void,
        question_size: u32,
        answer: *mut c_void,
        answer_room: u32,
        answer_size: *mut u32,
        overlapped: *mut c_void,
    ) -> i32;
    pub(super) fn GetVolumeInformationW(
        root: *const u16,
        name: *mut u16,
        name_size: u32,
        serial: *mut u32,
        longest: *mut u32,
        flags: *mut u32,
        system: *mut u16,
        system_size: u32,
    ) -> i32;
    pub(super) fn SetThreadErrorMode(mode: u32, old: *mut u32) -> i32;
    pub(super) fn FileTimeToSystemTime(from: *const FILETIME, to: *mut SYSTEMTIME) -> i32;
    pub(super) fn SystemTimeToFileTime(from: *const SYSTEMTIME, to: *mut FILETIME) -> i32;
    pub(super) fn SystemTimeToTzSpecificLocalTimeEx(
        zone: *const c_void,
        from: *const SYSTEMTIME,
        to: *mut SYSTEMTIME,
    ) -> i32;
}

#[link(name = "ntdll")]
unsafe extern "system" {
    /// Opens a file by its name in an open folder, which nothing else of the system can.
    pub(super) fn NtCreateFile(
        file: *mut Handle,
        access: u32,
        which: *const OBJECT_ATTRIBUTES,
        status: *mut [usize; 2],
        size: *const i64,
        attributes: u32,
        share: u32,
        create: u32,
        how: u32,
        more: *const c_void,
        more_size: u32,
    ) -> i32;
    pub(super) safe fn RtlNtStatusToDosError(status: i32) -> u32;
}

#[link(name = "ole32")]
unsafe extern "system" {
    pub(super) fn CoInitializeEx(reserved: *const c_void, how: u32) -> i32;
    pub(super) safe fn CoUninitialize();
    pub(super) fn CoCreateInstance(
        class: *const Guid,
        outer: *mut c_void,
        context: u32,
        id: *const Guid,
        out: *mut *mut c_void,
    ) -> i32;
    pub(super) fn CoTaskMemFree(memory: *mut c_void);
}

#[link(name = "shell32")]
unsafe extern "system" {
    pub(super) fn SHCreateItemFromParsingName(
        path: *const u16,
        context: *mut c_void,
        id: *const Guid,
        out: *mut *mut c_void,
    ) -> i32;
    pub(super) fn SHGetKnownFolderPath(id: *const Guid, flags: u32, user: Handle, path: *mut *mut u16) -> i32;
    pub(super) fn ShellExecuteExW(what: *mut SHELLEXECUTEINFOW) -> i32;
}

/// The answer of a call that says 0 when it failed.
pub(super) fn done(answer: i32) -> io::Result<()> {
    if answer == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}

/// The answer of a call of COM or of the shell.
pub(super) fn ok(answer: i32) -> io::Result<()> {
    if answer >= 0 { Ok(()) } else { Err(error_of(answer)) }
}

/// The error behind a code of COM or of the shell.
pub(super) fn error_of(code: i32) -> io::Error {
    let code = code as u32;
    // The shell has numbers of its own, without words, for what the system has both for.
    let plain = match code {
        0x8027_0021 | 0x8027_0022 | 0x8027_0002 => 5,
        0x8027_0023 | 0x8027_0024 => 3,
        0x8027_0027 | 0x8027_0028 => 32,
        0x8027_0032 | 0x8027_0033 => 112,
        0x8027_001d | 0x8027_001e | 0x8027_0038 => 206,
        0x8027_0035..=0x8027_0037 | 0x8027_003a => return no_bin(),
        _ if code >> 16 == 0x8007 => code & 0xffff,
        _ => code,
    };
    io::Error::from_raw_os_error(plain as i32)
}

pub(super) fn no_bin() -> io::Error {
    io::Error::new(io::ErrorKind::Unsupported, "the disk has no Recycle Bin that takes it")
}

/// The path as the system takes it: UTF-16 with a zero at the end, and in the form that may be long when it is.
pub(super) fn wide(path: &Path) -> io::Result<Vec<u16>> {
    /// The most letters of a folder without that form, less some.
    const SHORT: usize = 240;
    let path = std::path::absolute(path)?;
    let mut text: Vec<u16> = path.as_os_str().encode_wide().collect();
    if text.contains(&0) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "there is a zero in the path"));
    }
    let starts = |with: &str| text.starts_with(&with.encode_utf16().collect::<Vec<_>>());
    if text.len() > SHORT && !starts(r"\\?\") && !starts(r"\\.\") {
        text = if starts(r"\\") {
            r"\\?\UNC".encode_utf16().chain(text[1..].iter().copied()).collect()
        } else {
            r"\\?\".encode_utf16().chain(text).collect()
        };
    }
    text.push(0);
    Ok(text)
}

/// The path as the shell takes it: UTF-16 with a zero at the end, in the plain form.
pub(super) fn wide_plain(path: &Path) -> io::Result<Vec<u16>> {
    let path = std::path::absolute(crate::places::plain(path.into()))?;
    Ok(path.as_os_str().encode_wide().chain([0]).collect())
}

/// The path that the system wrote into memory of its own, which is freed.
///
/// # Safety
///
/// `path` is null, or a text with a zero at its end that `CoTaskMemFree` takes.
pub(super) unsafe fn take_path(path: *mut u16) -> Option<PathBuf> {
    if path.is_null() {
        return None;
    }
    // SAFETY: the caller says that there is a zero, and nothing uses the text after this.
    unsafe {
        let length = (0..).take_while(|&at| *path.add(at) != 0).count();
        let text = OsString::from_wide(std::slice::from_raw_parts(path, length));
        CoTaskMemFree(path.cast());
        Some(text.into())
    }
}

/// Runs `work` where the shell can be asked: on a thread that is its own apartment.
pub(super) fn with_shell<T: Send + 'static>(work: impl FnOnce() -> io::Result<T> + Send + 'static) -> io::Result<T> {
    let thread = std::thread::Builder::new().name("organza-files".into()).spawn(move || {
        // SAFETY: the reserved argument is null.
        ok(unsafe { CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) })?;
        let done = work();
        CoUninitialize();
        done
    })?;
    thread.join().unwrap_or_else(|_| Err(io::Error::other("the shell of the system did not answer")))
}
