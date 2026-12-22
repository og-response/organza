//! The dialogs run on a desktop of their own, which is never on the screen.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use std::{fs, ptr};

use super::*;
use crate::sys::Handle;

const WM_COMMAND: u32 = 0x111;
const OK: usize = 1;
const CANCEL: usize = 2;
const ALL_RIGHTS: u32 = 0x1000_0000;

#[link(name = "user32")]
unsafe extern "system" {
    fn CreateDesktopW(
        name: *const u16,
        device: *const u16,
        mode: *const c_void,
        flags: u32,
        rights: u32,
        security: *const c_void,
    ) -> Handle;
    fn SetThreadDesktop(desktop: Handle) -> i32;
    fn CloseDesktop(desktop: Handle) -> i32;
    fn FindWindowW(class: *const u16, title: *const u16) -> Hwnd;
    fn IsWindowVisible(window: Hwnd) -> i32;
    fn PostMessageW(window: Hwnd, message: u32, wparam: usize, lparam: isize) -> i32;
}

/// Shows `dialog` where nobody sees it, and presses `button` until it is closed.
fn answered(dialog: FileDialog, button: usize) -> Vec<PathBuf> {
    let title = dialog.title.clone().expect("the title finds the window");
    let name = wide(&format!("organza file dialog {} {title}", std::process::id()));
    // SAFETY: the name ends with a zero, and the rest is null.
    let desktop = unsafe { CreateDesktopW(name.as_ptr(), ptr::null(), ptr::null(), 0, ALL_RIGHTS, ptr::null()) };
    assert!(!desktop.is_null(), "a desktop of the test's own");
    let desktop = desktop as usize;
    // SAFETY: the desktop is open, and the thread that calls this is new.
    let enter = move || assert_ne!(unsafe { SetThreadDesktop(desktop as Handle) }, 0);
    let closed = AtomicBool::new(false);
    let files = thread::scope(|threads| {
        threads.spawn(|| {
            enter();
            let (class, title) = (wide("#32770"), wide(&title));
            let end = Instant::now() + Duration::from_secs(30);
            while !closed.load(Ordering::Relaxed) {
                if Instant::now() > end + Duration::from_secs(10) {
                    // Nobody else can end the call that shows it.
                    eprintln!("the dialog {:?} does not close", dialog.title);
                    std::process::exit(101);
                }
                // SAFETY: the strings end with a zero. A window that closed meanwhile gets nothing.
                unsafe {
                    let window = FindWindowW(class.as_ptr(), title.as_ptr());
                    let late = Instant::now() > end;
                    if !window.is_null() && IsWindowVisible(window) != 0 {
                        PostMessageW(window, WM_COMMAND, if late { CANCEL } else { button }, 0);
                    }
                }
                thread::sleep(Duration::from_millis(100));
            }
        });
        let shown = threads.spawn(|| {
            enter();
            let files = choose(ptr::null_mut(), &dialog);
            closed.store(true, Ordering::Relaxed);
            files
        });
        shown.join().unwrap()
    });
    // SAFETY: both threads on the desktop ended.
    unsafe { CloseDesktop(desktop as Handle) };
    files.unwrap()
}

/// An empty folder of the test's own.
fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("organza-{}-{name}", std::process::id()));
    fs::create_dir_all(&folder).unwrap();
    // The system answers with the long names, and the folder of the tests can have a short one.
    let whole = folder.canonicalize().unwrap();
    whole.to_str().unwrap().trim_start_matches(r"\\?\").into()
}

#[test]
fn a_cancelled_dialog_chooses_nothing() {
    assert_eq!(answered(FileDialog::open_many().title("cancelled"), CANCEL), Vec::<PathBuf>::new());
}

#[test]
fn a_file_is_saved_in_the_folder_under_the_name_with_the_extension_of_its_type() {
    let folder = folder("save-ä");
    let dialog = FileDialog::save("naïve 日本").title("save").start_in(&folder).filter("Text", &["txt", "md"]);
    assert_eq!(answered(dialog, OK), [folder.join("naïve 日本.txt")]);
    fs::remove_dir(&folder).unwrap();
}

#[test]
fn the_folder_that_a_dialog_starts_in_can_be_chosen() {
    let folder = folder("folder");
    let dialog = FileDialog::folder().title("folder").start_in(&folder).filter("Not for folders", &["txt"]);
    assert_eq!(answered(dialog, OK), std::slice::from_ref(&folder));
    fs::remove_dir(&folder).unwrap();
}

#[test]
fn the_system_is_told_what_kind_of_dialog_it_is() {
    let options = |dialog: FileDialog| {
        let told = thread::spawn(move || {
            let _apartment = shell::Apartment::enter().unwrap();
            let shown = shell::open_dialog().unwrap();
            prepare(&shown, &dialog).unwrap();
            let mut options = 0;
            // SAFETY: the call writes a number.
            unsafe { shown.GetOptions(&mut options) }.ok("GetOptions").unwrap();
            options
        });
        told.join().unwrap()
    };
    let missing = FileDialog::open().start_in("no such folder").filter("Pictures", &["png", "jpg"]);
    let (one, many, folder) = (options(missing), options(FileDialog::open_many()), options(FileDialog::folder()));
    let all = shell::MANY | shell::PICK_FOLDERS | shell::FILE_EXISTS;
    assert_eq!(one & all, shell::FILE_EXISTS);
    assert_eq!(many & all, shell::FILE_EXISTS | shell::MANY);
    // The system adds that the folder exists.
    assert_eq!(folder & (shell::MANY | shell::PICK_FOLDERS), shell::PICK_FOLDERS);
    let patterns = patterns(&FileDialog::open().filter("Pictures", &["png", "jpg"]).filters[0]);
    assert_eq!(patterns, "*.png;*.jpg");
}
