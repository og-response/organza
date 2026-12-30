//! `IFileOperation` puts files in the Recycle Bin and says where they went. It asks an object of ours before each one,
//! which is the only way to hear that a file would be gone for good, and to stop that.

use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::ptr::null_mut;
use std::sync::atomic::{AtomicU32, Ordering, fence};

use super::sys::*;
use super::within::Held;

const FILE_OPERATION: Guid = Guid::new(0x3ad05575_8857_4850_9277_11b85bdb8e09);
const IFILE_OPERATION: Guid = Guid::new(0x947aab5f_0a5c_4c13_b4d6_4bf7836fc9f8);
const ISHELL_ITEM: Guid = Guid::new(0x43826d1e_e718_42ee_bc55_a1e261c37bfe);
const ISINK: Guid = Guid::new(0x04b0f1a7_9490_44bc_96e1_4296a31252e2);
const IUNKNOWN: Guid = Guid::new(0x00000000_0000_0000_c000_000000000046);

const E_NOINTERFACE: i32 = 0x8000_4002_u32 as i32;
const E_ABORT: i32 = 0x8000_4004_u32 as i32;
/// The name of an item that is its path.
const SIGDN_FILESYSPATH: u32 = 0x8005_8000;
/// The file goes to the Recycle Bin. Without it, it would be gone.
const TSF_DELETE_RECYCLE_IF_POSSIBLE: u32 = 0x80;

/// A pointer to an object of COM, which starts with a pointer to its table.
type This = *mut c_void;
type Text = *const u16;

#[repr(C)]
struct Unknown {
    query: unsafe extern "system" fn(This, *const Guid, *mut *mut c_void) -> i32,
    retain: unsafe extern "system" fn(This) -> u32,
    release: unsafe extern "system" fn(This) -> u32,
}

/// The table of `IFileOperation`. Its methods are found by their places, also those that are not called.
#[repr(C)]
struct OperationTable {
    unknown: Unknown,
    advise: usize,
    unadvise: usize,
    set_flags: unsafe extern "system" fn(This, u32) -> i32,
    between: [usize; 12],
    delete_item: unsafe extern "system" fn(This, This, This) -> i32,
    delete_items: usize,
    new_item: usize,
    perform: unsafe extern "system" fn(This) -> i32,
}

/// The table of `IShellItem`.
#[repr(C)]
struct ItemTable {
    unknown: Unknown,
    bind: usize,
    parent: usize,
    display_name: unsafe extern "system" fn(This, u32, *mut *mut u16) -> i32,
}

/// The table of `IFileOperationProgressSink`.
#[repr(C)]
struct SinkTable {
    unknown: Unknown,
    start: unsafe extern "system" fn(This) -> i32,
    finish: unsafe extern "system" fn(This, i32) -> i32,
    before_rename: unsafe extern "system" fn(This, u32, This, Text) -> i32,
    after_rename: unsafe extern "system" fn(This, u32, This, Text, i32, This) -> i32,
    before_move: unsafe extern "system" fn(This, u32, This, This, Text) -> i32,
    after_move: unsafe extern "system" fn(This, u32, This, This, Text, i32, This) -> i32,
    before_copy: unsafe extern "system" fn(This, u32, This, This, Text) -> i32,
    after_copy: unsafe extern "system" fn(This, u32, This, This, Text, i32, This) -> i32,
    before_delete: unsafe extern "system" fn(This, u32, This) -> i32,
    after_delete: unsafe extern "system" fn(This, u32, This, i32, This) -> i32,
    before_new: unsafe extern "system" fn(This, u32, This, Text) -> i32,
    after_new: unsafe extern "system" fn(This, u32, This, Text, Text, u32, i32, This) -> i32,
    progress: unsafe extern "system" fn(This, u32, u32) -> i32,
    others: [unsafe extern "system" fn(This) -> i32; 3],
}

static SINK: SinkTable = SinkTable {
    unknown: Unknown { query, retain, release },
    start: plain,
    finish: any_code,
    before_rename: any_name,
    after_rename: any_named,
    before_move: any_place,
    after_move: any_placed,
    before_copy: any_place,
    after_copy: any_placed,
    before_delete,
    after_delete,
    before_new: any_name,
    after_new: any_new,
    progress: any_count,
    others: [plain; 3],
};

/// What is heard of the file that goes to the Recycle Bin.
#[repr(C)]
struct Sink {
    table: &'static SinkTable,
    count: AtomicU32,
    is_refused: Cell<bool>,
    /// How it ended, and where the file is now.
    ended: RefCell<Option<(i32, Option<PathBuf>)>>,
}

unsafe extern "system" fn query(this: This, id: *const Guid, out: *mut *mut c_void) -> i32 {
    // SAFETY: the system gives an id and a place for the answer.
    unsafe {
        if *id != ISINK && *id != IUNKNOWN {
            *out = null_mut();
            return E_NOINTERFACE;
        }
        retain(this);
        *out = this;
    }
    0
}

unsafe extern "system" fn retain(this: This) -> u32 {
    // SAFETY: only a sink has the table with this method.
    unsafe { (*this.cast::<Sink>()).count.fetch_add(1, Ordering::Relaxed) + 1 }
}

unsafe extern "system" fn release(this: This) -> u32 {
    let sink = this.cast::<Sink>();
    // SAFETY: as above. The last reference takes the box back, after every other use of it.
    unsafe {
        let left = (*sink).count.fetch_sub(1, Ordering::Release) - 1;
        if left == 0 {
            fence(Ordering::Acquire);
            drop(Box::from_raw(sink));
        }
        left
    }
}

unsafe extern "system" fn before_delete(this: This, flags: u32, _: This) -> i32 {
    // SAFETY: as above.
    let sink = unsafe { &*this.cast::<Sink>() };
    if flags & TSF_DELETE_RECYCLE_IF_POSSIBLE != 0 {
        return 0;
    }
    sink.is_refused.set(true);
    E_ABORT
}

unsafe extern "system" fn after_delete(this: This, _: u32, _: This, code: i32, now: This) -> i32 {
    // SAFETY: as above, and `now` is null or an item that lives as long as the call.
    let (sink, now) = unsafe { (&*this.cast::<Sink>(), if now.is_null() { None } else { path_of(now) }) };
    // What is in a folder is told of too, and the folder itself last.
    sink.ended.replace(Some((code, now)));
    0
}

unsafe extern "system" fn plain(_: This) -> i32 {
    0
}

unsafe extern "system" fn any_code(_: This, _: i32) -> i32 {
    0
}

unsafe extern "system" fn any_count(_: This, _: u32, _: u32) -> i32 {
    0
}

unsafe extern "system" fn any_name(_: This, _: u32, _: This, _: Text) -> i32 {
    0
}

unsafe extern "system" fn any_named(_: This, _: u32, _: This, _: Text, _: i32, _: This) -> i32 {
    0
}

unsafe extern "system" fn any_place(_: This, _: u32, _: This, _: This, _: Text) -> i32 {
    0
}

unsafe extern "system" fn any_placed(_: This, _: u32, _: This, _: This, _: Text, _: i32, _: This) -> i32 {
    0
}

unsafe extern "system" fn any_new(_: This, _: u32, _: This, _: Text, _: Text, _: u32, _: i32, _: This) -> i32 {
    0
}

/// An object of COM that is released once.
struct Owned(This);

impl Owned {
    /// What `make` wrote.
    ///
    /// # Safety
    ///
    /// When the call succeeds it has written an object with a reference that is given away.
    unsafe fn made(make: impl FnOnce(*mut *mut c_void) -> i32) -> io::Result<Owned> {
        let mut object = null_mut();
        ok(make(&mut object))?;
        if object.is_null() { Err(io::Error::other("the shell gave nothing")) } else { Ok(Owned(object)) }
    }

    /// Its table.
    ///
    /// # Safety
    ///
    /// The object has the interface that `T` is the table of.
    unsafe fn table<T>(&self) -> &T {
        // SAFETY: an object starts with the pointer to its table, and the caller says which one it is.
        unsafe { &**self.0.cast::<*const T>() }
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: every object has these methods, and the reference is given back once.
        unsafe { (self.table::<Unknown>().release)(self.0) };
    }
}

/// The path of an item.
///
/// # Safety
///
/// `item` is an `IShellItem`.
unsafe fn path_of(item: This) -> Option<PathBuf> {
    let mut path = null_mut();
    // SAFETY: the caller says so. The call writes null or a text, which is taken once.
    unsafe {
        let table = &**item.cast::<*const ItemTable>();
        ok((table.display_name)(item, SIGDN_FILESYSPATH, &mut path)).ok()?;
        take_path(path)
    }
}

pub(crate) fn trash(path: &Path) -> io::Result<PathBuf> {
    let path = wide_plain(path)?;
    with_shell(move || throw(&path))
}

/// Puts the file at `path`, a text with a zero at its end, in the Recycle Bin. The thread is in an apartment.
fn throw(path: &[u16]) -> io::Result<PathBuf> {
    const FOF_SILENT: u32 = 0x4;
    const FOF_NOCONFIRMATION: u32 = 0x10;
    const FOF_ALLOWUNDO: u32 = 0x40;
    const FOF_NOERRORUI: u32 = 0x400;
    const FOFX_RECYCLEONDELETE: u32 = 0x8_0000;
    const FOFX_EARLYFAILURE: u32 = 0x10_0000;
    const FLAGS: u32 =
        FOF_SILENT | FOF_NOCONFIRMATION | FOF_ALLOWUNDO | FOF_NOERRORUI | FOFX_RECYCLEONDELETE | FOFX_EARLYFAILURE;
    let sink = Box::new(Sink {
        table: &SINK,
        count: AtomicU32::new(1),
        is_refused: Cell::new(false),
        ended: RefCell::new(None),
    });
    let sink = Owned(Box::into_raw(sink).cast());
    // SAFETY: each call gets live objects of the interfaces that it is declared with and places for its answers. The
    // sink is one of ours, and lives until the last reference to it is given back.
    let (performed, heard) = unsafe {
        let item = Owned::made(|out| SHCreateItemFromParsingName(path.as_ptr(), null_mut(), &ISHELL_ITEM, out))?;
        let operation =
            Owned::made(|out| CoCreateInstance(&FILE_OPERATION, null_mut(), CLSCTX_ALL, &IFILE_OPERATION, out))?;
        let table = operation.table::<OperationTable>();
        ok((table.set_flags)(operation.0, FLAGS))?;
        ok((table.delete_item)(operation.0, item.0, sink.0))?;
        (ok((table.perform)(operation.0)), &*sink.0.cast::<Sink>())
    };
    if heard.is_refused.get() {
        return Err(no_bin());
    }
    match heard.ended.take() {
        Some((code, _)) if code < 0 => Err(error_of(code)),
        Some((_, Some(now))) => Ok(now),
        _ => Err(performed.err().unwrap_or_else(|| io::Error::other("the shell did not say where it went"))),
    }
}

/// Removes the note of a file that was at `path` in the Recycle Bin and is there no more.
pub(crate) fn forget(path: &Path) {
    if let Some(note) = note_of(path) {
        let _ = fs::remove_file(path.with_file_name(note));
    }
}

/// The same, where the folder that the file was in is `files`, which is open.
pub(crate) fn forget_within(files: &Held, path: &Path) {
    if let Some(note) = note_of(path) {
        let _ = files.remove(note.as_ref(), false);
    }
}

/// The name of the note beside a file in the Recycle Bin.
fn note_of(path: &Path) -> Option<String> {
    let is_bin = |name: &std::ffi::OsStr| name.eq_ignore_ascii_case("$Recycle.Bin");
    let bin = path.parent().and_then(Path::parent).and_then(Path::file_name).is_some_and(is_bin);
    let rest = path.file_name().and_then(|name| name.to_str()).and_then(|name| name.strip_prefix("$R"));
    rest.filter(|_| bin).map(|rest| format!("$I{rest}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::list::tests::Scratch;

    #[test]
    fn a_file_and_a_folder_go_to_the_recycle_bin_and_come_back() {
        let dir = Scratch::new();
        dir.write("a b.txt", "one");
        fs::create_dir(dir.0.join("folder")).unwrap();
        dir.write("folder/in it.txt", "two");
        for name in ["a b.txt", "folder"] {
            let path = dir.0.join(name);
            let now = trash(&path.canonicalize().unwrap()).unwrap();
            assert!(!path.exists() && now.exists(), "{}", now.display());
            let note = now.file_name().unwrap().to_str().unwrap().replacen("$R", "$I", 1);
            let note = now.with_file_name(note);
            assert!(note.exists(), "{}", note.display());
            crate::rename(&now, &path).unwrap();
            assert!(path.exists() && !now.exists() && !note.exists());
        }
        assert_eq!(fs::read_to_string(dir.0.join("folder/in it.txt")).unwrap(), "two");
        let now = trash(&dir.0.join("folder").canonicalize().unwrap()).unwrap();
        let note = now.with_file_name(note_of(&now).unwrap());
        assert!(note.exists() && crate::delete(&now, &mut |_, _| true));
        assert!(!now.exists() && !note.exists());
    }

    #[test]
    fn a_file_that_another_program_holds_stays() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = Scratch::new();
        dir.write("held", "one");
        let held = fs::File::options().read(true).share_mode(1).open(dir.0.join("held")).unwrap();
        let failed = trash(&dir.0.join("held"));
        assert!(failed.is_err() && dir.0.join("held").exists(), "{failed:?}");
        drop(held);
    }

    #[test]
    fn a_file_that_would_be_gone_is_refused() {
        let sink = Box::into_raw(Box::new(Sink {
            table: &SINK,
            count: AtomicU32::new(1),
            is_refused: Cell::new(false),
            ended: RefCell::new(None),
        }));
        // SAFETY: the sink is alive until its one reference is released, and its table is its own.
        unsafe {
            let table = (*sink).table;
            assert_eq!((table.before_delete)(sink.cast(), TSF_DELETE_RECYCLE_IF_POSSIBLE, null_mut()), 0);
            assert!(!(*sink).is_refused.get());
            assert_eq!((table.before_delete)(sink.cast(), 0, null_mut()), E_ABORT);
            assert!((*sink).is_refused.get());
            assert_eq!((table.unknown.release)(sink.cast()), 0);
        }
    }
}
