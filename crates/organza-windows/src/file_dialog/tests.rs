//! The dialogs run on a desktop of their own, which is never on the screen.

use std::cell::RefCell;
use std::sync::mpsc;
use std::{fs, ptr};

use super::*;
use crate::sys::win32::{IsWindowVisible, PostMessageW, SetTimer};
use crate::testing::on_hidden_desktop;

const WM_COMMAND: u32 = 0x111;
const OK: usize = 1;
const CANCEL: usize = 2;

#[allow(non_snake_case)]
#[link(name = "user32", kind = "raw-dylib")]
unsafe extern "system" {
    fn FindWindowW(class: *const u16, title: *const u16) -> Hwnd;
}

thread_local! {
    /// The title of the dialog on this thread, and the button that is pressed in it.
    static PRESSED: RefCell<(Vec<u16>, usize)> = const { RefCell::new((Vec::new(), 0)) };
}

/// The dialog's own loop runs this until the dialog is closed.
unsafe extern "system" fn press(_: Hwnd, _: u32, _: usize, _: u32) {
    PRESSED.with_borrow(|(title, button)| {
        let class = wide("#32770");
        // SAFETY: both names end with a zero. A window that is not there gets nothing.
        unsafe {
            let window = FindWindowW(class.as_ptr(), title.as_ptr());
            if !window.is_null() && IsWindowVisible(window) != 0 {
                PostMessageW(window, WM_COMMAND, *button, 0);
            }
        }
    });
}

/// Shows `dialog` where nobody sees it, and presses `button` until it is closed.
fn answered(dialog: FileDialog, button: usize) -> Vec<PathBuf> {
    let title = wide(dialog.title.as_deref().expect("the title finds the window"));
    let (tell, told) = mpsc::channel();
    on_hidden_desktop(move || {
        PRESSED.set((title, button));
        // SAFETY: the procedure has the form of one for a timer, which belongs to this thread.
        unsafe { SetTimer(ptr::null_mut(), 0, 100, press as *const std::ffi::c_void) };
        tell.send(choose(ptr::null_mut(), &dialog).unwrap()).unwrap();
    });
    told.recv().unwrap()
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
    let dialog = FileDialog::folder().title("folder").button("Move & keep").start_in(&folder);
    let dialog = dialog.filter("Not for folders", &["txt"]);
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
