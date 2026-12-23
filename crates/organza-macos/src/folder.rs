//! The system's panel in which the user chooses a folder.

use std::cell::RefCell;
use std::path::{Path, PathBuf};

use organza::Ui;

use crate::clipboard::file_url;
use crate::sys::appkit::{CHOSEN, NSOpenPanel};
use crate::sys::block::Block;
use crate::sys::dispatch::on_main_queue;
use crate::sys::foundation::NSString;
use crate::sys::{MainThreadMarker, Retained};
use crate::{on_main, view};

/// What waits for the folder.
type Then = Box<dyn FnOnce(&mut Ui, PathBuf) + Send>;

thread_local! {
    /// The panel that is open, on the main thread.
    static OPEN: RefCell<Option<(Retained<NSOpenPanel>, Then)>> = const { RefCell::new(None) };
}

/// Asks the user for a folder in the system's panel, on the window that
/// [`run`](crate::run) or [`open`](crate::open) opened, and answers at once. Callable from any thread.
///
/// The panel says `message`, has `button` on the button that chooses, and shows
/// `start` first. `then` runs as in [`on_main`] with the folder that was
/// chosen, and does not run when the user cancels. While a panel is open, or
/// without a window, nothing is asked.
pub fn choose_folder(message: &str, button: &str, start: &Path, then: impl FnOnce(&mut Ui, PathBuf) + Send + 'static) {
    let (message, button) = (message.to_string(), button.to_string());
    let start = start.to_path_buf();
    // Between two events: the panel tells the window of itself, which it only hears while no handler runs.
    on_main_queue(move || show(&message, &button, &start, Box::new(then)));
}

fn show(message: &str, button: &str, start: &Path, then: Then) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let Some(window) = view::window().filter(|_| OPEN.with_borrow(Option::is_none)) else { return };
    let panel = NSOpenPanel::new(mtm);
    panel.set_chooses_files(false);
    panel.set_chooses_folders(true);
    panel.set_makes_folders(true);
    panel.set_message(Some(&NSString::from_text(message)));
    panel.set_button(Some(&NSString::from_text(button)));
    panel.set_folder(file_url(start).as_deref());
    OPEN.set(Some((panel.clone(), then)));
    panel.show_on(&window, &Block::new(done));
}

/// The user is done with the panel.
fn done(answer: isize) {
    let Some((panel, then)) = OPEN.take() else { return };
    let folder = panel.chosen().filter(|_| answer == CHOSEN).and_then(|folder| folder.path());
    if let Some(folder) = folder {
        let folder = PathBuf::from(folder.to_string());
        on_main(move |ui| then(ui, folder));
    }
}
