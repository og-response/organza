//! What a window copied, in the forms that other programs of a desktop ask for.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::{Rc, Weak};
use std::sync::Arc;

use crate::uris;

/// The names of plain text, the best first. The upper ones are those of X11, which some programs still offer alone.
pub const TEXTS: [&str; 5] = ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain", "STRING", "TEXT"];

/// The names of a list of files, the best first. File managers of GNOME that are some years old know the last alone.
pub const FILES: [&str; 2] = ["text/uri-list", "x-special/gnome-copied-files"];

/// The names of pictures, the best first. This program gives the first alone.
pub const PICTURES: [&str; 3] = ["image/png", "image/jpeg", "image/bmp"];

/// A text, files, or a picture as the bytes of a PNG file.
#[derive(Clone)]
pub enum Copied {
    Text(Arc<str>),
    Files(Arc<[PathBuf]>),
    Picture(Arc<[u8]>),
}

thread_local! {
    /// What a window of this program copied last. The window has it for as long as the clipboard does.
    static LAST: RefCell<Weak<Copied>> = const { RefCell::new(Weak::new()) };
}

/// Takes note of what a window copied. It keeps the answer until the clipboard has something else.
pub fn keep(copied: Copied) -> Rc<Copied> {
    let copied = Rc::new(copied);
    LAST.replace(Rc::downgrade(&copied));
    copied
}

/// What the clipboard has, when a window of this program copied it. No window can ask another one for it as it asks
/// other programs: they have one thread, which would wait for itself.
pub fn ours() -> Option<Rc<Copied>> {
    LAST.with_borrow(Weak::upgrade)
}

impl Copied {
    /// The names of the forms that it has.
    pub fn forms(&self) -> &'static [&'static str] {
        match self {
            Copied::Text(_) => &TEXTS,
            Copied::Files(_) => &FILES,
            Copied::Picture(_) => &PICTURES[..1],
        }
    }

    /// It in the form `name`.
    pub fn in_form(&self, name: &str) -> Vec<u8> {
        match self {
            Copied::Text(text) => text.as_bytes().to_vec(),
            Copied::Picture(png) => png.to_vec(),
            Copied::Files(files) if name == FILES[1] => {
                // It says first what is to be done with them.
                let lines: Vec<_> =
                    std::iter::once("copy".into()).chain(files.iter().map(|file| uris::of(file))).collect();
                lines.join("\n").into_bytes()
            }
            Copied::Files(files) => files.iter().flat_map(|file| (uris::of(file) + "\r\n").into_bytes()).collect(),
        }
    }

    pub fn text(&self) -> Option<String> {
        if let Copied::Text(text) = self { Some(text.to_string()) } else { None }
    }

    pub fn files(&self) -> Vec<PathBuf> {
        if let Copied::Files(files) = self { files.to_vec() } else { Vec::new() }
    }

    pub fn picture(&self) -> Option<Vec<u8>> {
        if let Copied::Picture(png) = self { Some(png.to_vec()) } else { None }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_a_window_copied_is_known_until_it_lets_go_of_it() {
        let text = |text: &str| Copied::Text(text.into());
        let seen = || ours().and_then(|copied| copied.text());
        let first = keep(text("one"));
        assert_eq!(seen().as_deref(), Some("one"));
        let second = keep(text("two"));
        drop(first);
        assert_eq!(seen().as_deref(), Some("two"), "the last one counts");
        drop(second);
        assert_eq!(seen(), None);
    }

    #[test]
    fn a_picture_is_given_byte_for_byte() {
        let png = [0x89, b'P', 0, 0xff];
        let copied = Copied::Picture(png.as_slice().into());
        assert_eq!((copied.forms(), copied.in_form("image/png")), (&["image/png"][..], png.to_vec()));
        assert_eq!((copied.picture(), copied.text(), copied.files()), (Some(png.to_vec()), None, Vec::new()));
        assert_eq!(Copied::Text("a".into()).picture(), None);
    }

    #[test]
    fn files_are_read_back_from_each_form() {
        let files = ["/tmp/a b.txt", "/tmp/50% of it?#.txt", "/tmp/Ёлка/\u{1f384}"].map(PathBuf::from);
        let copied = Copied::Files(files.as_slice().into());
        for name in copied.forms() {
            let list = String::from_utf8(copied.in_form(name)).expect("letters");
            assert_eq!(uris::files(&list), files, "{list}");
            assert!(list.is_ascii());
        }
        assert_eq!(copied.in_form(FILES[1]).split(|&byte| byte == b'\n').next(), Some(&b"copy"[..]));
        assert_eq!((copied.text(), copied.files()), (None, files.to_vec()));
    }
}
