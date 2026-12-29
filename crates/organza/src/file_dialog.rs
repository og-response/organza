//! The system's dialogs that choose files. A handler asks with
//! [`Ui::choose_files`], the platform shows the dialog and gives the answer
//! back with [`Ui::answer_file_dialog`].

use std::collections::VecDeque;
use std::path::PathBuf;

use crate::tree::Ui;

/// What a [`FileDialog`] chooses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileDialogKind {
    /// One file that exists.
    Open,
    /// One or more files that exist.
    OpenMany,
    /// A folder that exists.
    Folder,
    /// Where to write a file. The dialog asks before one that exists is taken.
    Save,
}

/// A dialog of the system that chooses files.
///
/// ```
/// use organza::FileDialog;
/// let dialog = FileDialog::open_many().title("Add pictures").filter("Pictures", &["png", "jpg"]);
/// ```
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileDialog {
    /// What it chooses.
    pub kind: FileDialogKind,
    /// The title. Without one the system uses its own, such as "Open".
    pub title: Option<String>,
    /// The word on the button that chooses. Without one the system uses its own.
    pub button: Option<String>,
    /// The folder it starts in. Without one the system takes the last one used.
    pub folder: Option<PathBuf>,
    /// The name a file to write starts with. Empty for the other kinds.
    pub name: String,
    /// The types of files that the user can choose between. Without any, every file can be chosen.
    pub filters: Vec<FileFilter>,
}

/// A type of files in a [`FileDialog`]: its name, and the extensions of its files without the dot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileFilter {
    /// The name the user reads.
    pub name: String,
    /// The extensions, without the dot and in the case they were given.
    pub extensions: Vec<String>,
}

impl FileDialog {
    /// Chooses a file to read.
    pub fn open() -> FileDialog {
        FileDialog::of(FileDialogKind::Open)
    }

    /// Chooses one or more files to read.
    pub fn open_many() -> FileDialog {
        FileDialog::of(FileDialogKind::OpenMany)
    }

    /// Chooses a folder.
    pub fn folder() -> FileDialog {
        FileDialog::of(FileDialogKind::Folder)
    }

    /// Chooses where to write a file, which is called `name` until the user calls it something else.
    pub fn save(name: impl Into<String>) -> FileDialog {
        FileDialog { name: name.into(), ..FileDialog::of(FileDialogKind::Save) }
    }

    fn of(kind: FileDialogKind) -> FileDialog {
        FileDialog { kind, title: None, button: None, folder: None, name: String::new(), filters: Vec::new() }
    }

    /// Sets the title.
    pub fn title(mut self, title: impl Into<String>) -> FileDialog {
        self.title = Some(title.into());
        self
    }

    /// Sets the word on the button that chooses, such as "Move".
    pub fn button(mut self, word: impl Into<String>) -> FileDialog {
        self.button = Some(word.into());
        self
    }

    /// Starts in `folder`. One that does not exist is not used.
    pub fn start_in(mut self, folder: impl Into<PathBuf>) -> FileDialog {
        self.folder = Some(folder.into());
        self
    }

    /// Adds a type of files: its name for the user, and the extensions of its
    /// files, with or without the dot. The first one added is chosen at the start.
    /// One without extensions is not added.
    pub fn filter(mut self, name: impl Into<String>, extensions: &[&str]) -> FileDialog {
        let bare = |extension: &&str| extension.trim_start_matches('.').to_string();
        let extensions: Vec<String> = extensions.iter().map(bare).filter(|e| !e.is_empty()).collect();
        if !extensions.is_empty() {
            self.filters.push(FileFilter { name: name.into(), extensions });
        }
        self
    }
}

/// The number of a dialog that the page asked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct FileDialogId(u64);

type Chosen = Box<dyn FnOnce(&mut Ui, Vec<PathBuf>)>;

/// The dialogs the page asked for. One is open at a time.
#[derive(Default)]
pub(crate) struct FileDialogs {
    asked: u64,
    waiting: VecDeque<(FileDialogId, FileDialog, Chosen)>,
    open: Option<(FileDialogId, Chosen)>,
}

impl Ui {
    /// Shows a dialog of the system, and runs `chosen` with what the user chose:
    /// one path, or more with [`FileDialog::open_many`], or none when the dialog
    /// was cancelled or could not be shown. The page goes on meanwhile. A dialog
    /// asked for while another one is open comes after it.
    ///
    /// A window of `organza-windows` and `organza-macos` shows them. In a
    /// headless run the test answers, see [`Ui::take_file_dialog`].
    pub fn choose_files(&mut self, dialog: FileDialog, chosen: impl FnOnce(&mut Ui, Vec<PathBuf>) + 'static) {
        let dialogs = self.window.file_dialogs.get_or_insert_default();
        dialogs.asked += 1;
        dialogs.waiting.push_back((FileDialogId(dialogs.asked), dialog, Box::new(chosen)));
    }

    /// For a platform crate: the next dialog to show. None while the last one has no answer yet.
    pub fn take_file_dialog(&mut self) -> Option<(FileDialogId, FileDialog)> {
        let dialogs = self.window.file_dialogs.as_deref_mut()?;
        if dialogs.open.is_some() {
            return None;
        }
        let (id, dialog, chosen) = dialogs.waiting.pop_front()?;
        dialogs.open = Some((id, chosen));
        Some((id, dialog))
    }

    /// For a platform crate: the dialog `id` closed with these files, or with
    /// none when it was cancelled. Nothing happens for one that has its answer.
    pub fn answer_file_dialog(&mut self, id: FileDialogId, files: Vec<PathBuf>) {
        let dialogs = self.window.file_dialogs.as_deref_mut();
        if let Some((_, chosen)) = dialogs.and_then(|d| d.open.take_if(|(open, _)| *open == id)) {
            chosen(self, files);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use super::*;
    use crate::text::FakeText;
    use crate::{div, size};

    #[test]
    fn dialogs_come_one_after_another_and_each_is_answered_once() {
        let mut ui = Ui::new(Box::new(FakeText::default()), size(100., 100.), 1., div());
        let heard = Rc::new(RefCell::new(Vec::new()));
        let hear = |name: &'static str| {
            let heard = heard.clone();
            move |_: &mut Ui, files: Vec<PathBuf>| heard.borrow_mut().push((name, files))
        };
        assert!(ui.take_file_dialog().is_none());
        ui.choose_files(FileDialog::open(), hear("first"));
        ui.choose_files(FileDialog::save("a.txt"), hear("second"));
        let (first, dialog) = ui.take_file_dialog().unwrap();
        assert_eq!(dialog, FileDialog::open());
        assert!(ui.take_file_dialog().is_none(), "one is open");
        ui.answer_file_dialog(first, vec!["x".into()]);
        ui.answer_file_dialog(first, vec!["y".into()]);
        let (second, dialog) = ui.take_file_dialog().unwrap();
        assert_eq!((dialog.kind, dialog.name.as_str()), (FileDialogKind::Save, "a.txt"));
        ui.answer_file_dialog(first, vec!["z".into()]);
        ui.answer_file_dialog(second, Vec::new());
        assert_eq!(*heard.borrow(), [("first", vec!["x".into()]), ("second", vec![])]);
        assert!(ui.take_file_dialog().is_none());
    }

    #[test]
    fn an_answer_can_ask_for_the_next_dialog() {
        let mut ui = Ui::new(Box::new(FakeText::default()), size(100., 100.), 1., div());
        ui.choose_files(FileDialog::folder(), |ui, files| {
            ui.choose_files(FileDialog::open().start_in(&files[0]), |_, _| {});
        });
        let (id, _) = ui.take_file_dialog().unwrap();
        ui.answer_file_dialog(id, vec!["folder".into()]);
        assert_eq!(ui.take_file_dialog().unwrap().1.folder, Some("folder".into()));
    }

    #[test]
    fn a_filter_takes_extensions_with_and_without_the_dot_and_needs_one() {
        let dialog = FileDialog::open().filter("Pictures", &[".png", "JPG", ""]).filter("Nothing", &["", "."]);
        assert_eq!(
            dialog.filters,
            [FileFilter { name: "Pictures".into(), extensions: vec!["png".into(), "JPG".into()] }]
        );
    }
}
