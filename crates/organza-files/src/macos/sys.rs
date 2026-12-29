//! The parts of macOS that the crate calls, by the names and with the numbers of
//! the SDK's headers. Nothing here comes from another crate.

use std::ffi::{CStr, c_char, c_int, c_void};

/// Which facts of a file are asked for, or which it has: `sys/attr.h`. Each is
/// a set of bits, and the facts follow in the order of the bits.
#[repr(C)]
pub(super) struct attrlist {
    pub bitmapcount: u16,
    pub reserved: u16,
    pub commonattr: u32,
    pub volattr: u32,
    pub dirattr: u32,
    pub fileattr: u32,
    pub forkattr: u32,
}

pub(super) const ATTR_BIT_MAP_COUNT: u16 = 5;
pub(super) const ATTR_CMN_NAME: u32 = 0x1;
pub(super) const ATTR_CMN_OBJTYPE: u32 = 0x8;
pub(super) const ATTR_CMN_MODTIME: u32 = 0x400;
pub(super) const ATTR_CMN_FLAGS: u32 = 0x4_0000;
/// Whether reading the file failed, and why.
pub(super) const ATTR_CMN_ERROR: u32 = 0x2000_0000;
/// Which facts the file has. They come before all others.
pub(super) const ATTR_CMN_RETURNED_ATTRS: u32 = 0x8000_0000;
/// Whether a disk is mounted on the folder: `DIR_MNTSTATUS_MNTPOINT`.
pub(super) const ATTR_DIR_MOUNTSTATUS: u32 = 0x4;
pub(super) const ATTR_FILE_DATALENGTH: u32 = 0x200;
pub(super) const DIR_MNTSTATUS_MNTPOINT: u32 = 0x1;

/// The kinds of files in `sys/vnode.h`.
pub(super) const VDIR: u32 = 2;
pub(super) const VLNK: u32 = 5;
/// The flags of a file that the Finder hides and of a folder that stands for one on another disk, in `sys/stat.h`.
pub(crate) const UF_HIDDEN: u32 = 0x8000;
pub(super) const SF_FIRMLINK: u32 = 0x80_0000;
/// The ways to open in `fcntl.h`: only a folder, and without keeping its disk from being taken out.
pub(super) const O_DIRECTORY: i32 = 0x10_0000;
pub(super) const O_EVTONLY: i32 = 0x8000;
/// The error of a file that is gone, in `errno.h`.
pub(super) const ENOENT: u32 = 2;
/// The errors of `errno.h` that say that a file system cannot do something.
pub(super) const EINVAL: i32 = 22;
pub(super) const ENOTSUP: i32 = 45;
/// What a folder answers whose names may be read, but nothing about the files.
pub(super) const EACCES: i32 = 13;
/// What else a disk or the system answers that does not take an attribute: it is not for everyone to set, it is too
/// large, its name is too long, or it went in the meantime.
pub(super) const EPERM: i32 = 1;
pub(super) const E2BIG: i32 = 7;
pub(super) const ENAMETOOLONG: i32 = 63;
pub(super) const ENOATTR: i32 = 93;
/// The error of a full disk.
pub(super) const ENOSPC: i32 = 28;

unsafe extern "C" {
    pub(super) fn getattrlistbulk(
        folder: c_int,
        wanted: *mut attrlist,
        buffer: *mut c_void,
        size: usize,
        options: u64,
    ) -> c_int;
}

/// `struct statfs` of `sys/mount.h`: the flags of a disk, and all else of it.
#[repr(C)]
pub(super) struct Disk {
    before: [u64; 8],
    pub flags: u32,
    after: [u32; 525],
}

impl Default for Disk {
    fn default() -> Disk {
        Disk { before: [0; 8], flags: 0, after: [0; 525] }
    }
}

/// A disk of the system's own, which the Finder does not show.
pub(super) const MNT_DONTBROWSE: u32 = 0x10_0000;

unsafe extern "C" {
    #[cfg_attr(target_arch = "x86_64", link_name = "statfs$INODE64")]
    pub(super) fn statfs(path: *const c_char, facts: *mut Disk) -> c_int;
}

/// The flags of a file that nobody may change or remove, or only add to, in `sys/stat.h`.
pub(crate) const LOCKED: u32 = 0x2 | 0x4;
/// Those, the same of the system, and those of its own files. A file with one of them cannot be removed.
pub(crate) const KEPT: u32 = LOCKED | 0x2_0000 | 0x4_0000 | 0x8_0000 | 0x10_0000;

/// What a disk can do: `ATTR_VOL_INFO` with `ATTR_VOL_CAPABILITIES`, the second of the four sets of bits, and the bit
/// that says that it keeps attributes with their file.
pub(super) const ATTR_VOL_CAPABILITIES: u32 = 0x8000_0000 | 0x2_0000;
pub(super) const VOL_CAPABILITIES_INTERFACES: usize = 1;
pub(super) const VOL_CAP_INT_EXTENDED_ATTR: u32 = 0x4000;
/// The rights to write and to search, in `unistd.h`.
pub(super) const W_OK: c_int = 0x2;
pub(super) const X_OK: c_int = 0x1;
/// Everything goes to the disk itself, and the call waits for it, in `unistd.h`.
pub(super) const SYNC_VOLUME_FULLSYNC: c_int = 0x1;
pub(super) const SYNC_VOLUME_WAIT: c_int = 0x2;

/// The numbers of `copyfile.h`: what is copied and how.
pub(super) const COPYFILE_STAT: u32 = 0x2;
pub(super) const COPYFILE_XATTR: u32 = 0x4;
/// With shared blocks where the disk can, and else with all but the access list, which may forbid to remove the copy.
/// A link stays a link.
pub(super) const COPYFILE_CLONE: u32 = 0x100_0000;
/// The facts of a copy that can be set or asked for.
pub(super) const COPYFILE_STATE_STATUS_CB: u32 = 6;
pub(super) const COPYFILE_STATE_STATUS_CTX: u32 = 7;
pub(super) const COPYFILE_STATE_COPIED: u32 = 8;
pub(super) const COPYFILE_STATE_XATTRNAME: u32 = 9;
/// What a copy tells of, the stages of that, and what it is answered.
pub(super) const COPYFILE_COPY_DATA: c_int = 4;
pub(super) const COPYFILE_COPY_XATTR: c_int = 5;
pub(super) const COPYFILE_FINISH: c_int = 2;
pub(super) const COPYFILE_ERR: c_int = 3;
pub(super) const COPYFILE_PROGRESS: c_int = 4;
pub(super) const COPYFILE_CONTINUE: c_int = 0;
pub(super) const COPYFILE_QUIT: c_int = 2;

/// The attribute that may be as large as a file, and that a link has its own: `sys/xattr.h`.
pub(super) const RESOURCE_FORK: &CStr = c"com.apple.ResourceFork";
pub(super) const XATTR_NOFOLLOW: c_int = 0x1;

/// `copyfile_callback_t`: what, its stage, the state, the paths from and to, and the context.
pub(super) type CopyCallback =
    extern "C" fn(c_int, c_int, *mut c_void, *const c_char, *const c_char, *mut c_void) -> c_int;

/// Paths that are not whole start in the folder of the process: `fcntl.h`.
pub(super) const AT_FDCWD: c_int = -2;
/// Fails where something has the new name: `sys/stdio.h`.
pub(super) const RENAME_EXCL: u32 = 0x4;

unsafe extern "C" {
    pub(super) fn copyfile(from: *const c_char, to: *const c_char, state: *mut c_void, flags: u32) -> c_int;
    pub(super) fn fcopyfile(from: c_int, to: c_int, state: *mut c_void, flags: u32) -> c_int;
    pub(super) fn copyfile_state_alloc() -> *mut c_void;
    pub(super) fn copyfile_state_free(state: *mut c_void) -> c_int;
    pub(super) fn copyfile_state_get(state: *mut c_void, fact: u32, to: *mut c_void) -> c_int;
    pub(super) fn copyfile_state_set(state: *mut c_void, fact: u32, from: *const c_void) -> c_int;
    pub(super) fn renameatx_np(
        from_folder: c_int,
        from: *const c_char,
        to_folder: c_int,
        to: *const c_char,
        flags: u32,
    ) -> c_int;
    pub(super) fn lchflags(path: *const c_char, flags: u32) -> c_int;
    pub(super) fn getxattr(
        path: *const c_char,
        name: *const c_char,
        to: *mut c_void,
        size: usize,
        at: u32,
        options: c_int,
    ) -> isize;
    pub(super) fn access(path: *const c_char, rights: c_int) -> c_int;
    pub(super) fn sync_volume_np(path: *const c_char, how: c_int) -> c_int;
    pub(super) fn getattrlist(
        path: *const c_char,
        wanted: *mut attrlist,
        buffer: *mut c_void,
        size: usize,
        options: u32,
    ) -> c_int;
}

// Foundation has the class that knows the Trash, and the runtime of Objective-C sends its messages.
#[link(name = "Foundation", kind = "framework")]
unsafe extern "C" {}

#[link(name = "objc", kind = "dylib")]
unsafe extern "C-unwind" {
    pub(super) fn objc_getClass(name: *const c_char) -> *mut c_void;
    pub(super) fn sel_registerName(name: *const c_char) -> *const c_void;
    /// An entry that is cast to the signature of the method.
    pub(super) fn objc_msgSend();
    pub(super) fn objc_autoreleasePoolPush() -> *mut c_void;
    pub(super) fn objc_autoreleasePoolPop(pool: *mut c_void);
}

/// What a stream gives its callback: `FSEvents.h`.
#[repr(C)]
pub(super) struct FSEventStreamContext {
    pub version: isize,
    pub info: *mut c_void,
    pub retain: *const c_void,
    pub release: *const c_void,
    pub describe: *const c_void,
}

/// The stream, its info, how many changes there are, and the path, the flags and the number of each.
pub(super) type FSEventStreamCallback =
    extern "C" fn(*const c_void, *const c_void, usize, *const *const c_char, *const u32, *const u64);

pub(super) const EVENT_ID_SINCE_NOW: u64 = u64::MAX;
/// The flags of a stream: the first change is told at once, and the folder itself is watched.
pub(super) const CREATE_FLAG_NO_DEFER: u32 = 0x2;
pub(super) const CREATE_FLAG_WATCH_ROOT: u32 = 0x4;
/// The flags of a change that may be anywhere: folders to look through, changes that were lost (two flags), a
/// folder that moved, and disks that came or went.
pub(super) const EVENT_FLAGS_UNSURE: u32 = 0x1 | 0x2 | 0x4 | 0x20 | 0x40 | 0x80;

#[link(name = "CoreServices", kind = "framework")]
unsafe extern "C" {
    pub(super) fn FSEventStreamCreate(
        allocator: *const c_void,
        callback: FSEventStreamCallback,
        context: *const FSEventStreamContext,
        paths: *const c_void,
        since: u64,
        latency: f64,
        flags: u32,
    ) -> *mut c_void;
    pub(super) fn FSEventStreamSetDispatchQueue(stream: *mut c_void, queue: *mut c_void);
    pub(super) fn FSEventStreamStart(stream: *mut c_void) -> u8;
    pub(super) fn FSEventStreamStop(stream: *mut c_void);
    pub(super) fn FSEventStreamInvalidate(stream: *mut c_void);
    pub(super) fn FSEventStreamRelease(stream: *mut c_void);
}

/// `kCFStringEncodingUTF8`.
pub(super) const UTF8: u32 = 0x0800_0100;

/// The functions that an array of Core Foundation keeps its values with. Only its address is used.
#[repr(C)]
pub(super) struct CFArrayCallBacks([u8; 0]);

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    pub(super) static kCFTypeArrayCallBacks: CFArrayCallBacks;
    pub(super) fn CFStringCreateWithBytes(
        allocator: *const c_void,
        bytes: *const u8,
        length: isize,
        encoding: u32,
        external: u8,
    ) -> *const c_void;
    pub(super) fn CFArrayCreate(
        allocator: *const c_void,
        values: *const *const c_void,
        count: isize,
        callbacks: *const CFArrayCallBacks,
    ) -> *const c_void;
    pub(super) fn CFRelease(object: *const c_void);
}

/// What a folder may tell of itself: it was removed, it was renamed, its disk went (`dispatch/source.h`).
pub(super) const VNODE_GONE: usize = 0x1 | 0x20 | 0x40;

/// A kind of source. Only its address is used.
#[repr(C)]
pub(super) struct DispatchSourceType([u8; 0]);

unsafe extern "C" {
    pub(super) fn dispatch_queue_create(label: *const c_char, attributes: *const c_void) -> *mut c_void;
    pub(super) fn dispatch_async_f(queue: *mut c_void, context: *mut c_void, work: extern "C" fn(*mut c_void));
    pub(super) fn dispatch_release(object: *mut c_void);

    pub(super) static _dispatch_source_type_vnode: DispatchSourceType;
    pub(super) fn dispatch_source_create(
        kind: *const DispatchSourceType,
        handle: usize,
        mask: usize,
        queue: *mut c_void,
    ) -> *mut c_void;
    pub(super) fn dispatch_set_context(object: *mut c_void, context: *mut c_void);
    pub(super) fn dispatch_source_set_event_handler_f(source: *mut c_void, work: extern "C" fn(*mut c_void));
    pub(super) fn dispatch_source_set_cancel_handler_f(source: *mut c_void, work: extern "C" fn(*mut c_void));
    pub(super) fn dispatch_source_cancel(source: *mut c_void);
    pub(super) fn dispatch_resume(object: *mut c_void);
}

#[cfg(test)]
mod tests {
    use std::mem::{offset_of, size_of};

    use super::*;

    /// The numbers of the SDK's headers (macOS 27.2), as a C program printed them.
    #[test]
    fn every_number_and_every_struct_is_the_one_of_the_headers() {
        let bits = [
            (ATTR_CMN_NAME, 1),
            (ATTR_CMN_OBJTYPE, 8),
            (ATTR_CMN_MODTIME, 1024),
            (ATTR_CMN_FLAGS, 262_144),
            (ATTR_CMN_ERROR, 536_870_912),
            (ATTR_CMN_RETURNED_ATTRS, 2_147_483_648),
            (ATTR_DIR_MOUNTSTATUS, 4),
            (DIR_MNTSTATUS_MNTPOINT, 1),
            (ATTR_FILE_DATALENGTH, 512),
            (UF_HIDDEN, 32_768),
            (SF_FIRMLINK, 8_388_608),
            (ENOENT, 2),
            (CREATE_FLAG_NO_DEFER, 2),
            (CREATE_FLAG_WATCH_ROOT, 4),
            (EVENT_FLAGS_UNSURE, 231),
            (UTF8, 134_217_984),
            (LOCKED, 6),
            (KEPT, 1_966_086),
            (ATTR_VOL_CAPABILITIES, 2_147_614_720),
            (VOL_CAP_INT_EXTENDED_ATTR, 16_384),
            (COPYFILE_STAT, 2),
            (COPYFILE_XATTR, 4),
            (COPYFILE_CLONE, 16_777_216),
            (COPYFILE_STATE_STATUS_CB, 6),
            (COPYFILE_STATE_STATUS_CTX, 7),
            (COPYFILE_STATE_COPIED, 8),
            (COPYFILE_STATE_XATTRNAME, 9),
            (RENAME_EXCL, 4),
        ];
        assert!(bits.iter().all(|(ours, sdk)| ours == sdk), "{bits:?}");
        let stages = [COPYFILE_FINISH, COPYFILE_ERR, COPYFILE_PROGRESS, COPYFILE_CONTINUE, COPYFILE_QUIT];
        assert_eq!((AT_FDCWD, COPYFILE_COPY_DATA, COPYFILE_COPY_XATTR, stages), (-2, 4, 5, [2, 3, 4, 0, 2]));
        assert_eq!((ATTR_BIT_MAP_COUNT, VDIR, VLNK, EACCES, EINVAL, ENOTSUP), (5, 2, 5, 13, 22, 45));
        assert_eq!((EPERM, E2BIG, ENAMETOOLONG, ENOATTR, ENOSPC, XATTR_NOFOLLOW), (1, 7, 63, 93, 28, 1));
        assert_eq!((W_OK, X_OK, SYNC_VOLUME_FULLSYNC, SYNC_VOLUME_WAIT, VOL_CAPABILITIES_INTERFACES), (2, 1, 1, 2, 1));
        assert_eq!((O_DIRECTORY, O_EVTONLY, VNODE_GONE), (1_048_576, 32_768, 97));
        assert_eq!(EVENT_ID_SINCE_NOW, 18_446_744_073_709_551_615);
        let sets = [
            offset_of!(attrlist, commonattr),
            offset_of!(attrlist, volattr),
            offset_of!(attrlist, dirattr),
            offset_of!(attrlist, fileattr),
            offset_of!(attrlist, forkattr),
        ];
        assert_eq!((size_of::<attrlist>(), sets), (24, [4, 8, 12, 16, 20]));
        let context = [
            offset_of!(FSEventStreamContext, info),
            offset_of!(FSEventStreamContext, retain),
            offset_of!(FSEventStreamContext, release),
            offset_of!(FSEventStreamContext, describe),
        ];
        assert_eq!((size_of::<FSEventStreamContext>(), context), (40, [8, 16, 24, 32]));
    }
}
