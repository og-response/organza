//! The system clipboard: the general pasteboard that every app shares, or a
//! private pasteboard that only the holder sees.

use std::ffi::CString;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::atomic::{AtomicUsize, Ordering};

use organza::Clipboard;

use crate::sys::Retained;
use crate::sys::appkit::{NSPasteboard, pasteboard_png, pasteboard_text, pasteboard_tiff};
use crate::sys::foundation::{NSArray, NSData, NSString, NSURL};
use crate::sys::runtime::{ClassType, ObjectType};

/// Text on an AppKit pasteboard, for [`Ui::set_clipboard`](organza::Ui::set_clipboard),
/// or files and pictures, which an application copies and pastes itself.
pub struct SystemClipboard {
    pasteboard: Retained<NSPasteboard>,
    /// A private pasteboard is released when its clipboard is dropped.
    private: bool,
}

impl SystemClipboard {
    /// The general pasteboard, shared with every app.
    pub fn general() -> SystemClipboard {
        SystemClipboard { pasteboard: NSPasteboard::general(), private: false }
    }

    /// A pasteboard of its own. No other app sees it.
    pub fn private() -> SystemClipboard {
        SystemClipboard { pasteboard: a_pasteboard_of_its_own(), private: true }
    }

    /// The files that were copied, in this application or in another one such
    /// as the Finder. None when the clipboard holds something else.
    pub fn files(&self) -> Vec<PathBuf> {
        files_on(&self.pasteboard)
    }

    /// Copies `files`, so that they can be pasted here and in other applications.
    pub fn set_files(&mut self, files: &[impl AsRef<Path>]) {
        let urls: Vec<_> = files.iter().filter_map(|file| file_url(file.as_ref())).collect();
        let objects: Vec<_> = urls.iter().map(|url| url.as_object()).collect();
        self.pasteboard.clear();
        // SAFETY: the array holds only the addresses of files.
        unsafe { self.pasteboard.write_objects(&NSArray::from_slice(&objects)) };
    }
}

/// The address of the file or folder at `path`. A path with a 0 in it has none.
pub(crate) fn file_url(path: &Path) -> Option<Retained<NSURL>> {
    let text = CString::new(path.as_os_str().as_bytes()).ok()?;
    Some(NSURL::of_file(&text, path.is_dir(), None))
}

/// The paths of the file URLs on a pasteboard, in the order it holds them.
/// Other URLs, such as web links, are left out.
pub(crate) fn files_on(pasteboard: &NSPasteboard) -> Vec<PathBuf> {
    let classes = NSArray::from_slice(&[NSURL::class().as_object()]);
    // SAFETY: the class array holds only NSURL, and no options are given.
    let objects = unsafe { pasteboard.read_objects(&classes, None) };
    let Some(objects) = objects else { return Vec::new() };
    objects
        .iter()
        .filter_map(|o| o.downcast_ref::<NSURL>().filter(|url| url.is_file()).and_then(NSURL::path))
        .map(|p| PathBuf::from(p.to_string()))
        .collect()
}

/// An empty pasteboard that nothing else has the name of.
pub(crate) fn a_pasteboard_of_its_own() -> Retained<NSPasteboard> {
    static MADE: AtomicUsize = AtomicUsize::new(0);
    // `pasteboardWithUniqueName` gives two of them one name now and then: 2 of 1,600 made by eight programs at once.
    let name = format!("organza-{}-{}", process::id(), MADE.fetch_add(1, Ordering::Relaxed));
    let pasteboard = NSPasteboard::named(&NSString::from_text(&name));
    // One of a program that had the number of this one, and crashed, may still be there.
    pasteboard.clear();
    pasteboard
}

impl Clipboard for SystemClipboard {
    fn read(&mut self) -> Option<String> {
        self.pasteboard.string(pasteboard_text()).map(|text| text.to_string())
    }

    fn write(&mut self, text: &str) {
        self.pasteboard.clear();
        self.pasteboard.set_string(&NSString::from_text(text), pasteboard_text());
    }

    fn read_files(&mut self) -> Vec<PathBuf> {
        self.files()
    }

    fn write_files(&mut self, files: &[PathBuf]) {
        self.set_files(files);
    }

    fn read_picture(&mut self) -> Option<Vec<u8>> {
        // The Finder gives the icon of a copied file as a picture too.
        if !self.files().is_empty() {
            return None;
        }
        let data = |kind| self.pasteboard.data(kind);
        data(pasteboard_png()).or_else(|| data(pasteboard_tiff())).map(|picture| picture.to_vec())
    }

    fn write_picture(&mut self, png: &[u8]) {
        self.pasteboard.clear();
        self.pasteboard.set_data(Some(&NSData::from_slice(png)), pasteboard_png());
    }
}

impl Drop for SystemClipboard {
    fn drop(&mut self) {
        if self.private {
            self.pasteboard.release_globally();
        }
    }
}

#[cfg(test)]
mod tests {
    use organza::Image;

    use super::*;
    use crate::encode_png;

    #[test]
    fn what_is_written_to_a_private_pasteboard_is_read_back() {
        let mut clipboard = SystemClipboard::private();
        assert_eq!(clipboard.read(), None);
        clipboard.write("one\ntwo");
        assert_eq!(clipboard.read().as_deref(), Some("one\ntwo"));
        clipboard.write("");
        assert_eq!(clipboard.read().as_deref(), Some(""));
    }

    #[test]
    fn copied_files_are_read_back_and_text_takes_their_place() {
        let mut clipboard = SystemClipboard::private();
        assert!(clipboard.files().is_empty());
        let files = ["/tmp/a b.txt", "/tmp/50% of it?.txt", "/tmp/Ёлка/\u{1f384}"].map(PathBuf::from);
        for write in [|clipboard: &mut SystemClipboard, files| clipboard.set_files(files), Clipboard::write_files] {
            clipboard.write("");
            write(&mut clipboard, &files);
            assert_eq!((clipboard.files(), clipboard.read_files()), (files.to_vec(), files.to_vec()));
        }
        clipboard.write("text");
        assert!(clipboard.files().is_empty());
    }

    #[test]
    fn a_copied_picture_is_read_back_and_a_file_is_none() {
        let mut clipboard = SystemClipboard::private();
        assert_eq!(clipboard.read_picture(), None);
        let pixels = Image::new(2, 1, vec![255, 0, 0, 255, 0, 0, 255, 255]).expect("two pixels");
        let png = encode_png(&pixels).expect("a small picture");
        clipboard.write_picture(&png);
        assert_eq!((clipboard.read_picture(), clipboard.read()), (Some(png.clone()), None));
        clipboard.pasteboard.clear();
        clipboard.pasteboard.set_data(Some(&NSData::from_slice(b"tiff")), pasteboard_tiff());
        assert_eq!(clipboard.read_picture().as_deref(), Some(&b"tiff"[..]));
        clipboard.set_files(&["/tmp/a.png"]);
        clipboard.pasteboard.set_data(Some(&NSData::from_slice(&png)), pasteboard_png());
        assert_eq!(clipboard.read_picture(), None);
    }
}
