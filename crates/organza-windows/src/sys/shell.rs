//! The part of the Windows shell that knows files: the dialogs that choose them,
//! the items these answer with, and what files are when they are dragged.

use std::ffi::c_void;
use std::marker::PhantomData;
use std::ptr;

use super::Hwnd;
use super::com::{Com, Failed, Guid, HResult, IUnknown, Interface, interface};
use super::win32::IDataObject;

/// The dialog asks before a file that exists is taken.
pub const ASK_BEFORE_OVERWRITE: u32 = 0x2;
/// The dialog does not change the folder of the process.
pub const KEEP_WORKING_FOLDER: u32 = 0x8;
/// The dialog chooses folders.
pub const PICK_FOLDERS: u32 = 0x20;
/// Only what has a path in the file system can be chosen.
pub const ONLY_WITH_PATH: u32 = 0x40;
/// More than one can be chosen.
pub const MANY: u32 = 0x200;
/// The folder of what is chosen has to exist.
pub const FOLDER_EXISTS: u32 = 0x800;
/// The file that is chosen has to exist.
pub const FILE_EXISTS: u32 = 0x1000;

/// The name of an item that is its path in the file system.
const NAME_IS_PATH: u32 = 0x8005_8000;

/// The user closed the dialog without a choice.
pub const CANCELLED: HResult = HResult(0x8007_04c7_u32 as i32);

const OPEN_DIALOG: Guid = Guid::new(0xdc1c5a9c_e88a_4dde_a5a1_60f82a20aef7);
const SAVE_DIALOG: Guid = Guid::new(0xc0b4e2f3_ba21_4773_8dba_335ec946eb8b);
/// Items as what a drag or a copy of them gives.
const AS_DATA: Guid = Guid::new(0xb8c0bd9f_ed24_455c_83e6_d5390c4fe8c4);
/// The object lives in this process.
#[cfg(not(test))]
const IN_PROCESS: u32 = 1;

#[link(name = "ole32")]
unsafe extern "system" {
    fn OleInitialize(reserved: *mut c_void) -> HResult;
    fn OleUninitialize();
    #[cfg(not(test))]
    fn CoCreateInstance(
        class: *const Guid,
        outer: *mut c_void,
        context: u32,
        id: *const Guid,
        out: *mut *mut c_void,
    ) -> HResult;
    fn CoTaskMemFree(memory: *mut c_void);
}

#[link(name = "shell32")]
unsafe extern "system" {
    fn SHCreateItemFromParsingName(
        path: *const u16,
        context: *mut c_void,
        id: *const Guid,
        out: *mut *mut c_void,
    ) -> HResult;
    fn SHParseDisplayName(
        path: *const u16,
        context: *mut c_void,
        list: *mut *mut c_void,
        asked: u32,
        attributes: *mut u32,
    ) -> HResult;
    fn SHCreateShellItemArrayFromIDLists(
        count: u32,
        lists: *const *mut c_void,
        out: *mut *mut IShellItemArray,
    ) -> HResult;
    fn SHBindToObject(
        from: *mut c_void,
        list: *const c_void,
        context: *mut c_void,
        id: *const Guid,
        out: *mut *mut c_void,
    ) -> HResult;
    fn ILCombine(folder: *const c_void, inside: *const c_void) -> *mut c_void;
    fn ILFree(list: *mut c_void);
}

/// The thread's apartment for dialogs, for as long as this lives. It stays on the thread.
pub struct Apartment(PhantomData<*mut ()>);

impl Apartment {
    /// Enters it. An error when the thread is in one of another kind.
    pub fn enter() -> Result<Apartment, Failed> {
        // SAFETY: the reserved argument is null.
        unsafe { OleInitialize(ptr::null_mut()) }.ok("OleInitialize")?;
        Ok(Apartment(PhantomData))
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        // SAFETY: it was entered once, on this thread, as the type is not `Send`.
        unsafe { OleUninitialize() };
    }
}

/// A type of files: its name and patterns such as `*.png;*.jpg`, both with a zero at the end.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct FilterSpec {
    pub name: *const u16,
    pub patterns: *const u16,
}

interface! {
    /// A folder of the shell, with the one method of its first that is called here.
    IShellFolder, IShellFolderVtable: IUnknown, 0x000214e6_0000_0000_c000_000000000046 {
        fn ParseDisplayName(
            owner: Hwnd, context: *mut c_void, name: *mut u16, read: *mut u32, list: *mut *mut c_void,
            attributes: *mut u32,
        ) -> HResult;
    }
}

interface! {
    /// A file, a folder, or something else of the shell.
    IShellItem, IShellItemVtable: IUnknown, 0x43826d1e_e718_42ee_bc55_a1e261c37bfe {
        fn BindToHandler(
            context: *mut c_void, handler: *const Guid, id: *const Guid, out: *mut *mut c_void,
        ) -> HResult;
        fn GetParent(parent: *mut *mut IShellItem) -> HResult;
        fn GetDisplayName(kind: u32, name: *mut *mut u16) -> HResult;
        fn GetAttributes(mask: u32, attributes: *mut u32) -> HResult;
        fn Compare(other: *const IShellItem, hint: u32, order: *mut i32) -> HResult;
    }
}

interface! {
    /// Several of them.
    IShellItemArray, IShellItemArrayVtable: IUnknown, 0xb63ea76d_1f85_456f_a19c_48159efa858b {
        fn BindToHandler(
            context: *mut c_void, handler: *const Guid, id: *const Guid, out: *mut *mut c_void,
        ) -> HResult;
        fn GetPropertyStore(flags: i32, id: *const Guid, out: *mut *mut c_void) -> HResult;
        fn GetPropertyDescriptionList(key: *const c_void, id: *const Guid, out: *mut *mut c_void) -> HResult;
        fn GetAttributes(which: i32, mask: u32, attributes: *mut u32) -> HResult;
        fn GetCount(count: *mut u32) -> HResult;
        fn GetItemAt(index: u32, item: *mut *mut IShellItem) -> HResult;
        fn EnumItems(items: *mut *mut c_void) -> HResult;
    }
}

interface! {
    /// A window that takes the input of its owner until it closes.
    IModalWindow, IModalWindowVtable: IUnknown, 0xb4db1657_70d7_485e_8e3e_6fcb5a5c1802 {
        fn Show(owner: Hwnd) -> HResult;
    }
}

interface! {
    /// What the dialogs to open and to save have in common.
    IFileDialog, IFileDialogVtable: IModalWindow, 0x42f85136_db7e_439c_85f1_e4075d135fc8 {
        fn SetFileTypes(count: u32, types: *const FilterSpec) -> HResult;
        fn SetFileTypeIndex(from_one: u32) -> HResult;
        fn GetFileTypeIndex(from_one: *mut u32) -> HResult;
        fn Advise(events: *mut c_void, cookie: *mut u32) -> HResult;
        fn Unadvise(cookie: u32) -> HResult;
        fn SetOptions(options: u32) -> HResult;
        fn GetOptions(options: *mut u32) -> HResult;
        fn SetDefaultFolder(folder: *const IShellItem) -> HResult;
        fn SetFolder(folder: *const IShellItem) -> HResult;
        fn GetFolder(folder: *mut *mut IShellItem) -> HResult;
        fn GetCurrentSelection(item: *mut *mut IShellItem) -> HResult;
        fn SetFileName(name: *const u16) -> HResult;
        fn GetFileName(name: *mut *mut u16) -> HResult;
        fn SetTitle(title: *const u16) -> HResult;
        fn SetOkButtonLabel(label: *const u16) -> HResult;
        fn SetFileNameLabel(label: *const u16) -> HResult;
        fn GetResult(item: *mut *mut IShellItem) -> HResult;
        fn AddPlace(folder: *const IShellItem, place: i32) -> HResult;
        fn SetDefaultExtension(extension: *const u16) -> HResult;
        fn Close(answer: HResult) -> HResult;
        fn SetClientGuid(id: *const Guid) -> HResult;
        fn ClearClientData() -> HResult;
        fn SetFilter(filter: *mut c_void) -> HResult;
    }
}

interface! {
    /// The dialog to open files and folders.
    IFileOpenDialog, IFileOpenDialogVtable: IFileDialog, 0xd57c7288_d4ad_4768_be02_9d969532d960 {
        fn GetResults(items: *mut *mut IShellItemArray) -> HResult;
        fn GetSelectedItems(items: *mut *mut IShellItemArray) -> HResult;
    }
}

/// The dialog to open files and folders. It belongs to this thread, which is in an [`Apartment`].
pub fn open_dialog() -> Result<Com<IFileOpenDialog>, Failed> {
    dialog("CoCreateInstance of the open dialog", &OPEN_DIALOG)
}

/// The dialog to save a file, as [`open_dialog`].
pub fn save_dialog() -> Result<Com<IFileDialog>, Failed> {
    dialog("CoCreateInstance of the save dialog", &SAVE_DIALOG)
}

/// A program can stand in for the system's dialogs, when the user has chosen one that does.
#[cfg(not(test))]
fn dialog<I: Interface>(what: &'static str, class: &Guid) -> Result<Com<I>, Failed> {
    // SAFETY: a call that succeeds writes an owned object of the interface asked for.
    unsafe {
        Com::made(what, |out: *mut *mut I| CoCreateInstance(class, ptr::null_mut(), IN_PROCESS, &I::IID, out.cast()))
    }
}

/// In a test the dialog is always the system's own, so that no test starts a program of the user.
#[cfg(test)]
fn dialog<I: Interface>(what: &'static str, class: &Guid) -> Result<Com<I>, Failed> {
    use super::library::late_functions;

    interface! {
        /// Makes the objects of a class.
        IClassFactory, IClassFactoryVtable: IUnknown, 0x00000001_0000_0000_c000_000000000046 {
            fn CreateInstance(outer: *mut c_void, id: *const Guid, out: *mut *mut c_void) -> HResult;
            fn LockServer(lock: i32) -> HResult;
        }
    }
    late_functions! { "comdlg32.dll":
        /// The factory of one of the library's classes.
        fn DllGetClassObject(class: *const Guid, id: *const Guid, out: *mut *mut c_void) -> HResult;
    }
    // SAFETY: as in the other one.
    unsafe {
        let factory = Com::made("DllGetClassObject", |out: *mut *mut IClassFactory| {
            DllGetClassObject(class, &IClassFactory::IID, out.cast()).unwrap_or(HResult::NO_INTERFACE)
        })?;
        Com::made(what, |out: *mut *mut I| factory.CreateInstance(ptr::null_mut(), &I::IID, out.cast()))
    }
}

/// The item of a path, which is UTF-16 with a zero at the end. An error when nothing is there.
pub fn item(path: &[u16]) -> Result<Com<IShellItem>, Failed> {
    assert_eq!(path.last(), Some(&0));
    // SAFETY: the path ends with a zero, and a call that succeeds writes an owned item.
    unsafe {
        Com::made("SHCreateItemFromParsingName", |out: *mut *mut IShellItem| {
            SHCreateItemFromParsingName(path.as_ptr(), ptr::null_mut(), &IShellItem::IID, out.cast())
        })
    }
}

/// The path of `item` in the file system, as UTF-16 without a zero at the end.
pub fn path(item: &IShellItem) -> Result<Vec<u16>, Failed> {
    let mut name = ptr::null_mut();
    // SAFETY: a call that succeeds writes a string that ends with a zero, and is given back once.
    unsafe {
        item.GetDisplayName(NAME_IS_PATH, &mut name).ok("GetDisplayName")?;
        let length = (0..).take_while(|&at| *name.add(at) != 0).count();
        let path = std::slice::from_raw_parts(name, length).to_vec();
        CoTaskMemFree(name.cast());
        Ok(path)
    }
}

/// Where something is in the shell.
struct List(*mut c_void);

impl List {
    /// Where the path is, which is UTF-16 with a zero at the end. `None` when nothing is there.
    fn of(path: &[u16]) -> Option<List> {
        assert_eq!(path.last(), Some(&0));
        let mut list = ptr::null_mut();
        // SAFETY: the path ends with a zero, and a call that succeeds writes a list that is ours.
        let found = unsafe { SHParseDisplayName(path.as_ptr(), ptr::null_mut(), &mut list, 0, ptr::null_mut()) };
        List::made(found, list)
    }

    fn made(answer: HResult, list: *mut c_void) -> Option<List> {
        (!list.is_null()).then_some(List(list)).filter(|_| answer.0 >= 0)
    }
}

impl Drop for List {
    fn drop(&mut self) {
        // SAFETY: the shell made the list, and nobody else has it.
        unsafe { ILFree(self.0) };
    }
}

/// A folder that finds what is in it by the name alone. The shell reads every folder of a whole path again for each
/// file, which takes seconds for thousands of them.
struct Folder {
    /// Its path, up to and with the last separator.
    path: Vec<u16>,
    list: List,
    folder: Com<IShellFolder>,
}

impl Folder {
    fn of(path: &[u16]) -> Option<Folder> {
        let list = List::of(&[path, &[0]].concat())?;
        // SAFETY: the list lives through the call, which writes an owned folder when it succeeds.
        let folder = unsafe {
            Com::made("SHBindToObject", |out: *mut *mut IShellFolder| {
                SHBindToObject(ptr::null_mut(), list.0, ptr::null_mut(), &IShellFolder::IID, out.cast())
            })
        };
        Some(Folder { path: path.to_vec(), list, folder: folder.ok()? })
    }

    /// Where the file of `name` is, which ends with a zero.
    fn find(&self, name: &[u16]) -> Option<List> {
        assert!(name.len() > 1 && name.last() == Some(&0));
        let (mut name, mut list) = (name.to_vec(), ptr::null_mut());
        // SAFETY: the name ends with a zero and is ours to write to. A call that succeeds writes a list that is ours,
        // and both lists live through the call that makes one of them.
        unsafe {
            let (none, name) = (ptr::null_mut(), name.as_mut_ptr());
            let found =
                self.folder.ParseDisplayName(Hwnd::default(), none, name, ptr::null_mut(), &mut list, ptr::null_mut());
            let inside = List::made(found, list)?;
            List::made(HResult(0), ILCombine(self.list.0, inside.0))
        }
    }
}

/// What a drag of the files at `paths` gives to other programs. Each path is UTF-16 with a zero at
/// the end. A file that is not there is left out, and `None` is said when none is there.
pub fn data_of(paths: impl Iterator<Item = Vec<u16>>) -> Result<Option<Com<IDataObject>>, Failed> {
    let mut lists = Vec::new();
    let mut folder: Option<Folder> = None;
    for path in paths {
        let at = path.iter().rposition(|&unit| unit == u16::from(b'\\')).map_or(0, |at| at + 1);
        let (parent, name) = path.split_at(at);
        if folder.as_ref().is_none_or(|folder| folder.path != parent) {
            folder = Folder::of(parent);
        }
        // A drive has no name in a folder, and some folders of the system know their files by other names.
        let found = folder.as_ref().filter(|_| name.len() > 1).and_then(|folder| folder.find(name));
        lists.extend(found.or_else(|| List::of(&path)));
    }
    let places: Vec<*mut c_void> = lists.iter().map(|list| list.0).collect();
    if places.is_empty() {
        return Ok(None);
    }
    // SAFETY: the lists live through the first call, which copies them, and each
    // call that succeeds writes an owned object of the interface asked for.
    unsafe {
        let items = Com::made("SHCreateShellItemArrayFromIDLists", |out| {
            SHCreateShellItemArrayFromIDLists(places.len() as u32, places.as_ptr(), out)
        })?;
        let data = Com::made("BindToHandler", |out: *mut *mut IDataObject| {
            items.BindToHandler(ptr::null_mut(), &AS_DATA, &IDataObject::IID, out.cast())
        })?;
        Ok(Some(data))
    }
}
