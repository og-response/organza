//! This window has no dialogs that choose files: the crates of the systems do.

use organza::FileDialogId;
use organza_shell::queue;

/// Answers for a dialog that was never shown, as a job of the window's loop.
pub fn refuse(id: FileDialogId) {
    eprintln!("organza: the file dialog: this window has none, the crate of the system has");
    queue::push(Box::new(move |ui| ui.answer_file_dialog(id, Vec::new())));
}
