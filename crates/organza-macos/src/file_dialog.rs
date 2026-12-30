//! The system's panels that choose files. Each hangs on the window, and the
//! page goes on under it.

use std::cell::RefCell;
use std::path::PathBuf;

use organza::{FileDialog, FileDialogId, FileDialogKind, WindowId};
use organza_shell::queue;

use crate::clipboard::file_url;
use crate::sys::appkit::{NSModalResponse, NSOpenPanel, NSSavePanel, NSWindow, UTType};
use crate::sys::block::Block;
use crate::sys::foundation::{NSArray, NSString, NSURL};
use crate::sys::{MainThreadMarker, Retained};

/// A panel that is open.
pub enum Panel {
    Open(Retained<NSOpenPanel>),
    Save(Retained<NSSavePanel>),
}

thread_local! {
    /// The panels that are open, one at a time in a window. Only the main thread has any.
    static OPEN: RefCell<Vec<(WindowId, Panel)>> = const { RefCell::new(Vec::new()) };
}

/// Shows `dialog` on `window`, which has the page `of`. That gets the answer as a queued closure.
pub fn show(mtm: MainThreadMarker, window: &NSWindow, of: WindowId, id: FileDialogId, dialog: &FileDialog) {
    let panel = panel(mtm, dialog);
    let done = Block::new(move |response: NSModalResponse| {
        let panel = forget(of).filter(|_| response == NSModalResponse::OK);
        let files = panel.map(|panel| panel.files()).unwrap_or_default();
        queue::push_to(of, Box::new(move |ui| ui.answer_file_dialog(id, files)));
    });
    panel.shared().begin_on(window, &done);
    OPEN.with_borrow_mut(|open| open.push((of, panel)));
}

/// Lets go of the panel of a window, if one is open.
pub fn forget(of: WindowId) -> Option<Panel> {
    OPEN.with_borrow_mut(|open| {
        let at = open.iter().position(|(window, _)| *window == of)?;
        Some(open.swap_remove(at).1)
    })
}

impl Panel {
    /// What both kinds have.
    fn shared(&self) -> &NSSavePanel {
        match self {
            Panel::Open(panel) => panel,
            Panel::Save(panel) => panel,
        }
    }

    /// The paths that were chosen.
    fn files(&self) -> Vec<PathBuf> {
        let path = |url: &NSURL| url.path().map(|path| PathBuf::from(path.to_string()));
        match self {
            Panel::Save(panel) => panel.url().and_then(|url| path(&url)).into_iter().collect(),
            Panel::Open(panel) => {
                panel.urls().iter().filter_map(|o| o.downcast_ref::<NSURL>().and_then(path)).collect()
            }
        }
    }
}

/// The panel for `dialog`, not shown yet.
fn panel(mtm: MainThreadMarker, dialog: &FileDialog) -> Panel {
    let folders = dialog.kind == FileDialogKind::Folder;
    let panel = if dialog.kind == FileDialogKind::Save {
        Panel::Save(NSSavePanel::save_panel(mtm))
    } else {
        let panel = NSOpenPanel::open_panel(mtm);
        panel.set_chooses_files(!folders);
        panel.set_chooses_folders(folders);
        panel.set_chooses_many(dialog.kind == FileDialogKind::OpenMany);
        Panel::Open(panel)
    };
    let shared = panel.shared();
    shared.set_makes_folders(folders || dialog.kind == FileDialogKind::Save);
    if let Some(title) = &dialog.title {
        shared.set_message(&NSString::from_text(title));
    }
    if let Some(word) = &dialog.button {
        shared.set_button(&NSString::from_text(word));
    }
    if !dialog.name.is_empty() {
        shared.set_name(&NSString::from_text(&dialog.name));
    }
    let folder = dialog.folder.as_deref().and_then(|folder| std::path::absolute(folder).ok());
    if let Some(folder) = folder.filter(|folder| folder.is_dir()) {
        shared.set_folder(file_url(&folder).as_deref());
    }
    if !folders {
        shared.set_types(&NSArray::from_retained(&types(dialog)));
    }
    panel
}

/// The types of files that `dialog` lets through: the system's panel has no
/// choice between them, so all of them at once.
fn types(dialog: &FileDialog) -> Vec<Retained<UTType>> {
    let extensions = dialog.filters.iter().flat_map(|filter| &filter.extensions);
    extensions.filter_map(|extension| UTType::of_extension(&NSString::from_text(extension))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dialog_lets_through_the_types_of_all_its_filters() {
        let dialog = FileDialog::open().filter("Pictures", &["png", "jpg"]).filter("Mine", &["organza-test"]);
        assert_eq!(types(&dialog).len(), 3, "an extension that nobody knows has a type too");
        assert!(types(&FileDialog::open()).is_empty());
    }
}
