//! The dialogs of the desktop that choose files. Each runs on a thread of its
//! own, so the page goes on under it.

use std::io;
use std::path::PathBuf;
use std::thread;

use organza::{FileDialog, FileDialogId};
use organza_shell::queue;
use winit::event_loop::ActiveEventLoop;
use winit::window::Window;

/// Shows `dialog` over the window `parent`. The page gets the answer as a job of the window's loop.
pub fn show(parent: String, id: FileDialogId, dialog: FileDialog) {
    let files = move || {
        choose(&parent, &dialog).unwrap_or_else(|err| {
            eprintln!("organza: the file dialog: {err}");
            Vec::new()
        })
    };
    let shown = thread::Builder::new().name("file dialog".into()).spawn(move || answer(id, files()));
    if let Err(err) = shown {
        eprintln!("organza: the file dialog: {err}");
        answer(id, Vec::new());
    }
}

fn answer(id: FileDialogId, files: Vec<PathBuf>) {
    queue::push(Box::new(move |ui| ui.answer_file_dialog(id, files)));
}

#[cfg(target_os = "linux")]
fn choose(parent: &str, dialog: &FileDialog) -> io::Result<Vec<PathBuf>> {
    organza_linux::show_file_dialog(parent, dialog)
}

#[cfg(not(target_os = "linux"))]
fn choose(_: &str, _: &FileDialog) -> io::Result<Vec<PathBuf>> {
    Err(io::Error::new(io::ErrorKind::Unsupported, "this window has none, the crate of the system has"))
}

/// The window as a portal names it. Empty where it has no name for others: the
/// dialog is then a window beside it.
#[cfg(target_os = "linux")]
pub fn parent(window: &Window, event_loop: &ActiveEventLoop) -> String {
    use winit::platform::x11::ActiveEventLoopExtX11;

    // The number of a window of X11 is the one that X11 has for it.
    if event_loop.is_x11() { format!("x11:{:x}", u64::from(window.id())) } else { String::new() }
}

/// The window as a portal names it.
#[cfg(not(target_os = "linux"))]
pub fn parent(_: &Window, _: &ActiveEventLoop) -> String {
    String::new()
}
