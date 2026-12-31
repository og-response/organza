//! Files that are dragged onto the window from another program.
//!
//! The window takes them as a target of the system's drag and drop, which tells
//! the place of the pointer at each step. The cursor shows a copy only over a
//! node that takes files.

use std::cell::RefCell;
use std::ffi::OsString;
use std::os::windows::ffi::OsStringExt;
use std::path::PathBuf;
use std::ptr;
use std::rc::{Rc, Weak};
use std::slice;

use crate::sys::com::Object;
use crate::sys::win32::*;
use crate::sys::{Com, HResult, Handle};
use crate::window::Window;

/// The window that files are dragged onto.
pub(crate) struct Target {
    window: Weak<Window>,
    /// The files that are held over the window now. Those of its own page are not read, as the page has them.
    files: RefCell<Vec<PathBuf>>,
}

type TargetObject = Object<IDropTarget, Target>;

static TABLE: IDropTargetVtable = IDropTargetVtable {
    base: TargetObject::UNKNOWN,
    DragEnter: enter,
    DragOver: over,
    DragLeave: leave,
    Drop: drop_files,
};

impl Target {
    /// The object that the system calls for `window`.
    pub(crate) fn make(window: Weak<Window>) -> Com<IDropTarget> {
        // SAFETY: the table is the one of this type.
        unsafe { TargetObject::make(&TABLE, Target { window, files: RefCell::default() }) }
    }

    /// The window, while something is held over it that it can take.
    fn held(&self) -> Option<Rc<Window>> {
        self.window.upgrade().filter(|window| window.is_dragging_out.get() || !self.files.borrow().is_empty())
    }

    /// The files are held at `at`. Returns what a drop there does, of what the source allows.
    fn hold(&self, at: POINTL, allowed: u32) -> u32 {
        let taken = self.held().is_some_and(|window| window.files_over(at, &self.files.borrow()));
        if taken { effect(allowed) } else { DROPEFFECT_NONE }
    }
}

/// What taking files does to them, of what their source allows. A move would
/// delete them there.
fn effect(allowed: u32) -> u32 {
    if allowed & DROPEFFECT_COPY != 0 { DROPEFFECT_COPY } else { allowed & DROPEFFECT_LINK }
}

unsafe extern "system" fn enter(
    this: *const IDropTarget,
    data: *const IDataObject,
    _: u32,
    at: POINTL,
    effect: *mut u32,
) -> HResult {
    // SAFETY: the table is only in objects of this type, the data lives for the
    // call, and the effect has what is allowed and takes the answer.
    unsafe {
        let target = TargetObject::state(this);
        let is_own = target.window.upgrade().is_some_and(|window| window.is_dragging_out.get());
        target.files.replace(data.as_ref().filter(|_| !is_own).map(files_in).unwrap_or_default());
        *effect = target.hold(at, *effect);
    }
    HResult::OK
}

unsafe extern "system" fn over(this: *const IDropTarget, _: u32, at: POINTL, effect: *mut u32) -> HResult {
    // SAFETY: as in `enter`.
    unsafe { *effect = TargetObject::state(this).hold(at, *effect) };
    HResult::OK
}

unsafe extern "system" fn leave(this: *const IDropTarget) -> HResult {
    // SAFETY: as in `enter`.
    let target = unsafe { TargetObject::state(this) };
    let held = target.held();
    target.files.take();
    if let Some(window) = held {
        window.files_left();
    }
    HResult::OK
}

unsafe extern "system" fn drop_files(
    this: *const IDropTarget,
    _: *const IDataObject,
    _: u32,
    at: POINTL,
    allowed: *mut u32,
) -> HResult {
    // SAFETY: as in `enter`. The files are those that came in with the drag.
    unsafe {
        let target = TargetObject::state(this);
        let held = target.held();
        let files = target.files.take();
        let taken = held.is_some_and(|window| window.files_dropped(at, files));
        *allowed = if taken { effect(*allowed) } else { DROPEFFECT_NONE };
    }
    HResult::OK
}

/// The files that `data` holds, in the order it gives them.
pub(crate) fn files_in(data: &IDataObject) -> Vec<PathBuf> {
    let format = FORMATETC {
        format: CF_HDROP,
        device: ptr::null_mut(),
        aspect: DVASPECT_CONTENT,
        index: -1,
        medium: TYMED_HGLOBAL,
    };
    let mut medium = STGMEDIUM { medium: 0, handle: ptr::null_mut(), owner: ptr::null_mut() };
    // SAFETY: the format asks for a list of files in memory, and an answer that
    // succeeds is one, which is freed once after it was read.
    unsafe {
        if data.GetData(&format, &mut medium).0 != 0 {
            return Vec::new();
        }
        let files = listed(medium.handle);
        ReleaseStgMedium(&mut medium);
        files
    }
}

/// The files of a list of the format `CF_HDROP`.
///
/// # Safety
///
/// `list` is one, and nobody frees it meanwhile.
pub(crate) unsafe fn listed(list: Handle) -> Vec<PathBuf> {
    // SAFETY: the list is memory of the system, as the caller says. No more is read than it has, and it is
    // unlocked after that.
    let paths = unsafe {
        let start = GlobalLock(list).cast::<u8>();
        if start.is_null() {
            return Vec::new();
        }
        let paths = paths_of(slice::from_raw_parts(start, GlobalSize(list)));
        GlobalUnlock(list);
        paths
    };
    // SAFETY: the caller says so.
    paths.unwrap_or_else(|| unsafe { asked(list) })
}

/// The paths in the bytes of a list: a `DROPFILES`, then each path with a zero at its end, and one more zero. `None`
/// when they are not in UTF-16.
fn paths_of(list: &[u8]) -> Option<Vec<PathBuf>> {
    let number = |at: usize| Some(u32::from_ne_bytes(list.get(at..at + 4)?.try_into().ok()?));
    let (start, is_wide) = (number(0)?, number(16)? != 0);
    let units: Vec<u16> =
        list.get(start as usize..)?.as_chunks().0.iter().map(|unit| u16::from_ne_bytes(*unit)).collect();
    let paths = units.split(|&unit| unit == 0).take_while(|path| !path.is_empty());
    is_wide.then(|| paths.map(|path| PathBuf::from(OsString::from_wide(path))).collect())
}

/// The files of a list as the system tells them, which goes through all those before for each.
///
/// # Safety
///
/// As for [`listed`].
unsafe fn asked(list: Handle) -> Vec<PathBuf> {
    // SAFETY: the caller says so, and each path has the room that the call asked for.
    let query = |index, path, length| unsafe { DragQueryFileW(list, index, path, length) };
    let count = query(u32::MAX, ptr::null_mut(), 0);
    let files = (0..count).map(|index| {
        let length = query(index, ptr::null_mut(), 0);
        // The path comes with a zero at its end.
        let mut path = vec![0; length as usize + 1];
        let length = query(index, path.as_mut_ptr(), length + 1);
        PathBuf::from(OsString::from_wide(&path[..length as usize]))
    });
    files.collect()
}

/// Files of the folder `folder`, as Explorer gives them when the user drags them.
#[cfg(test)]
pub(crate) fn shell_data(folder: &str, names: &[&str]) -> Com<IDataObject> {
    use std::ffi::c_void;

    use crate::sys::{Guid, Interface};

    #[allow(non_snake_case)]
    #[link(name = "shell32", kind = "raw-dylib")]
    unsafe extern "system" {
        fn ILCreateFromPathW(path: *const u16) -> *mut c_void;
        fn ILFindLastID(list: *const c_void) -> *mut c_void;
        fn ILFree(list: *mut c_void);
        fn SHCreateDataObject(
            folder: *const c_void,
            count: u32,
            children: *const *mut c_void,
            inner: *const c_void,
            interface: &Guid,
            out: *mut *mut IDataObject,
        ) -> HResult;
    }

    let list = |path: &str| {
        // SAFETY: the path ends with a zero.
        let list = unsafe { ILCreateFromPathW(wide(path).as_ptr()) };
        assert!(!list.is_null(), "{path} is there");
        list
    };
    let parent = list(folder);
    let files: Vec<*mut c_void> = names.iter().map(|name| list(&format!(r"{folder}\{name}"))).collect();
    // SAFETY: the last part of each list is the file in its folder. The object
    // copies the lists, and they are freed once.
    unsafe {
        let children: Vec<*mut c_void> = files.iter().map(|file| ILFindLastID(*file)).collect();
        let count = children.len() as u32;
        let data = Com::made("SHCreateDataObject", |out| {
            SHCreateDataObject(parent, count, children.as_ptr(), ptr::null(), &IDataObject::IID, out)
        });
        files.into_iter().chain([parent]).for_each(|list| ILFree(list));
        data.expect("the files are there")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A list with its paths at 20, as bytes of `paths`.
    fn list(is_wide: bool, paths: &[u8]) -> Vec<u8> {
        let head = [20, 0, 0, 0, u32::from(is_wide)];
        head.iter().flat_map(|number| number.to_ne_bytes()).chain(paths.iter().copied()).collect()
    }

    #[test]
    fn a_list_is_read_up_to_its_end_whatever_it_says() {
        let units = |text: &str| text.encode_utf16().flat_map(u16::to_ne_bytes).collect::<Vec<u8>>();
        let files = |paths: &[&str]| Some(paths.iter().map(PathBuf::from).collect::<Vec<_>>());
        let both = units("C:\\a b\0C:\\\u{401}\0\0C:\\after\0");
        assert_eq!(paths_of(&list(true, &both)), files(&["C:\\a b", "C:\\\u{401}"]));
        assert_eq!(paths_of(&list(true, &units("C:\\no end"))), files(&["C:\\no end"]));
        assert_eq!(paths_of(&list(true, &[])), files(&[]));
        assert_eq!(paths_of(&list(false, b"C:\\a\0\0")), None);
        assert_eq!(paths_of(&[20, 0, 0]), None);
        let mut far = list(true, &both);
        far[..4].copy_from_slice(&u32::MAX.to_ne_bytes());
        assert_eq!(paths_of(&far), None);
    }

    #[test]
    fn a_list_that_is_not_in_utf16_is_read_by_the_system() {
        let bytes = list(false, b"C:\\a\0C:\\b c\0\0");
        let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
        // SAFETY: the memory has room for the bytes, and is freed once after it was read.
        let files = unsafe {
            ptr::copy_nonoverlapping(bytes.as_ptr(), GlobalLock(memory).cast(), bytes.len());
            GlobalUnlock(memory);
            let files = listed(memory);
            GlobalFree(memory);
            files
        };
        assert_eq!(files, ["C:\\a", "C:\\b c"].map(PathBuf::from));
    }
}
