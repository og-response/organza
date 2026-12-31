//! Files of the page that the user drags out of the window to another program.
//!
//! The system drags them, in a loop of its own that runs until the button is up.
//! So the drag starts from a message of the window, when nothing holds the page,
//! and the steps of our loop go on inside it, as they do while a window moves.
//! Over this window the files come back through its own target, in `files`.
//!
//! The other program may copy the files or link to them. It is never offered to
//! move them, and nothing is done to them here, whatever it says that it did.

use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::ptr;

use crate::messages::Event;
use crate::sys::win32::*;
use crate::sys::{Com, Failed, Hwnd, shell};
use crate::window::Window;

impl Window {
    /// Drags the files that the page gave, until the user lets them go.
    pub(crate) fn drag_files_out(&self) {
        let files = self.files_out.take();
        // Without a press they were let go already, and the system would drop them at once.
        if self.pressed.get() {
            self.is_dragging_out.set(true);
            ReleaseCapture();
            self.ask_step();
            if let Err(err) = drag(self.handle(), &files) {
                eprintln!("organza: {err}");
            }
            self.is_dragging_out.set(false);
        }
        // The system had the release of the button, and the pointer may be anywhere.
        self.pressed.set(false);
        self.inside.set(false);
        self.pointer.set(None);
        self.ask_modifiers();
        self.tell(Event::DragEnded);
    }
}

/// Has the system drag `files` from `window` until the button is up or the user cancels it.
fn drag(window: Hwnd, files: &[PathBuf]) -> Result<(), Failed> {
    let Some(data) = data_of(files)? else { return Ok(()) };
    let mut done = DROPEFFECT_NONE;
    // SAFETY: the window and the data live through the call. Without a source of
    // our own the system asks its own one, which ends the drag as Explorer does.
    let answer =
        unsafe { SHDoDragDrop(window, data.as_ptr(), ptr::null(), DROPEFFECT_COPY | DROPEFFECT_LINK, &mut done) };
    answer.ok("SHDoDragDrop")
}

/// What Explorer would give for `files`. Those that are gone are left out, and nothing is left when all are.
fn data_of(files: &[PathBuf]) -> Result<Option<Com<IDataObject>>, Failed> {
    shell::data_of(files.iter().map(|file| file.as_os_str().encode_wide().chain([0]).collect()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::files::files_in;
    use crate::testing::on_hidden_desktop;

    #[test]
    fn files_of_several_folders_are_given_without_those_that_are_gone() {
        on_hidden_desktop(|| {
            let _apartment = shell::Apartment::enter().expect("a thread of its own");
            let given = |files: &[&str]| {
                let files: Vec<PathBuf> = files.iter().map(PathBuf::from).collect();
                data_of(&files).expect("the shell answers").map(|data| files_in(&data))
            };
            let (folder, file) = (r"C:\Windows\System32", r"C:\Windows\explorer.exe");
            let other = r"C:\Windows\System32\drivers\etc\hosts";
            let (drive, windows) = (r"C:\", r"C:\Windows");
            let all = [folder, r"C:\Windows\it is gone", file, other, drive, windows, r"C:\gone\too"];
            assert_eq!(given(&all), Some([folder, file, other, drive, windows].map(PathBuf::from).into()));
            assert_eq!(given(&all[1..2]), None);
            assert_eq!(given(&[]), None);
        });
    }
}
