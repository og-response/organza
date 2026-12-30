//! The system's dialogs that choose files. Each runs on a thread of its own, so
//! the page goes on under it.

use std::ffi::OsString;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use std::thread;

use organza::{FileDialog, FileDialogId, FileDialogKind, FileFilter, WindowId};
use organza_shell::queue;

use crate::sys::library::wide;
use crate::sys::shell::{self, FilterSpec, IFileDialog, IShellItem};
use crate::sys::{Com, Failed, Hwnd};

/// Shows `dialog` over the window `owner`, which takes no input until it closes.
/// The page of `window` gets the answer as a job of its loop.
pub fn show(owner: Hwnd, window: WindowId, id: FileDialogId, dialog: FileDialog) {
    let owner = owner as usize;
    let shown = move || {
        let files = choose(owner as Hwnd, &dialog).unwrap_or_else(|err| {
            eprintln!("organza: {err}");
            Vec::new()
        });
        answer(window, id, files);
    };
    #[cfg(test)]
    let shown = crate::testing::on_this_desktop(shown);
    if let Err(err) = thread::Builder::new().name("file dialog".into()).spawn(shown) {
        eprintln!("organza: {err}");
        answer(window, id, Vec::new());
    }
}

fn answer(window: WindowId, id: FileDialogId, files: Vec<PathBuf>) {
    queue::push_to(window, Box::new(move |ui| ui.answer_file_dialog(id, files)));
}

/// Shows `dialog` on this thread until it closes. No files when it was cancelled.
fn choose(owner: Hwnd, dialog: &FileDialog) -> Result<Vec<PathBuf>, Failed> {
    let _apartment = shell::Apartment::enter()?;
    if dialog.kind == FileDialogKind::Save {
        let shown = shell::save_dialog()?;
        prepare(&shown, dialog)?;
        return if run(&shown, owner)? { Ok(vec![result(&shown)?]) } else { Ok(Vec::new()) };
    }
    let shown = shell::open_dialog()?;
    prepare(&shown, dialog)?;
    if !run(&shown, owner)? {
        return Ok(Vec::new());
    }
    // SAFETY: each call writes an owned object or a number.
    unsafe {
        let items = Com::made("GetResults", |out| shown.GetResults(out))?;
        let mut count = 0;
        items.GetCount(&mut count).ok("GetCount")?;
        (0..count).map(|at| path_of(&*Com::made("GetItemAt", |out| items.GetItemAt(at, out))?)).collect()
    }
}

/// Whether the user made a choice.
fn run(dialog: &IFileDialog, owner: Hwnd) -> Result<bool, Failed> {
    // SAFETY: the owner is a window, or null, or one that closed, which the call refuses.
    match unsafe { dialog.Show(owner) } {
        shell::CANCELLED => Ok(false),
        code => code.ok("IFileDialog::Show").map(|()| true),
    }
}

fn result(dialog: &IFileDialog) -> Result<PathBuf, Failed> {
    // SAFETY: the call writes an owned item.
    path_of(&*unsafe { Com::made("GetResult", |out| dialog.GetResult(out)) }?)
}

fn path_of(item: &IShellItem) -> Result<PathBuf, Failed> {
    shell::path(item).map(|path| OsString::from_wide(&path).into())
}

/// Tells the system's dialog what `dialog` asks for. What the user can do without
/// is only asked for: a program that stands in for the system's dialogs may lack it.
fn prepare(shown: &IFileDialog, dialog: &FileDialog) -> Result<(), Failed> {
    let kind = match dialog.kind {
        FileDialogKind::Open => shell::FILE_EXISTS,
        FileDialogKind::OpenMany => shell::FILE_EXISTS | shell::MANY,
        FileDialogKind::Folder => shell::PICK_FOLDERS,
        FileDialogKind::Save => shell::ASK_BEFORE_OVERWRITE,
    };
    let always = shell::KEEP_WORKING_FOLDER | shell::ONLY_WITH_PATH | shell::FOLDER_EXISTS;
    // SAFETY: every string ends with a zero and lives through its call, which copies it.
    unsafe {
        shown.SetOptions(always | kind).ok("SetOptions")?;
        if let Some(title) = &dialog.title {
            let _ = shown.SetTitle(wide(title).as_ptr());
        }
        if let Some(word) = &dialog.button {
            // One `&` would mark the letter after it as a key.
            let _ = shown.SetOkButtonLabel(wide(&word.replace('&', "&&")).as_ptr());
        }
        if !dialog.name.is_empty() {
            let _ = shown.SetFileName(wide(&dialog.name).as_ptr());
        }
        // The system refuses types of files where folders are chosen.
        if dialog.kind != FileDialogKind::Folder && !dialog.filters.is_empty() {
            let texts: Vec<_> = dialog.filters.iter().map(|f| (wide(&f.name), wide(&patterns(f)))).collect();
            let types: Vec<_> =
                texts.iter().map(|(name, all)| FilterSpec { name: name.as_ptr(), patterns: all.as_ptr() }).collect();
            let _ = shown.SetFileTypes(types.len() as u32, types.as_ptr());
            // It is added to a name without an extension, and follows the type that the user chooses.
            let _ = shown.SetDefaultExtension(wide(&dialog.filters[0].extensions[0]).as_ptr());
        }
        if let Some(folder) = dialog.folder.as_deref().and_then(folder_item) {
            let _ = shown.SetFolder(&*folder);
        }
    }
    Ok(())
}

/// The patterns of a type of files, as the system reads them: `*.png;*.jpg`.
fn patterns(filter: &FileFilter) -> String {
    filter.extensions.iter().map(|extension| format!("*.{extension}")).collect::<Vec<_>>().join(";")
}

/// The folder that a dialog starts in. `None` when it is no folder.
fn folder_item(folder: &Path) -> Option<Com<IShellItem>> {
    // The shell takes only a whole path, and none that starts with `\\?\`.
    let whole = std::path::absolute(folder).ok().filter(|path| path.is_dir())?;
    let path: Vec<u16> = whole.as_os_str().encode_wide().chain([0]).collect();
    shell::item(&path).ok()
}

#[cfg(test)]
mod tests;
