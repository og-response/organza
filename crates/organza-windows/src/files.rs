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
use std::rc::Weak;

use crate::sys::com::Object;
use crate::sys::win32::*;
use crate::sys::{Com, HResult, Handle};
use crate::window::Window;

/// The window that files are dragged onto.
pub(crate) struct Target {
    window: Weak<Window>,
    /// The files that are held over the window now.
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

    /// The files are held at `at`. Returns what a drop there does, of what the source allows.
    fn hold(&self, at: POINTL, allowed: u32) -> u32 {
        let files = self.files.borrow();
        let taken = !files.is_empty() && self.window.upgrade().is_some_and(|window| window.files_over(at, &files));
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
        target.files.replace(data.as_ref().map(files_in).unwrap_or_default());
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
    if !target.files.take().is_empty()
        && let Some(window) = target.window.upgrade()
    {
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
        let files = target.files.take();
        let taken = !files.is_empty() && target.window.upgrade().is_some_and(|window| window.files_dropped(at, files));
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
