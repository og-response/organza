//! What a window copied, in the forms that other programs of a desktop ask for.

use std::path::PathBuf;
use std::sync::Arc;

use crate::uris;

/// The names of plain text, the best first. The upper ones are those of X11, which some programs still offer alone.
pub const TEXTS: [&str; 5] = ["text/plain;charset=utf-8", "UTF8_STRING", "text/plain", "STRING", "TEXT"];

/// The names of a list of files, the best first. File managers of GNOME that are some years old know the last alone.
pub const FILES: [&str; 2] = ["text/uri-list", "x-special/gnome-copied-files"];

/// A text, or files.
#[derive(Clone)]
pub enum Copied {
    Text(Arc<str>),
    Files(Arc<[PathBuf]>),
}

impl Copied {
    /// The names of the forms that it has.
    pub fn forms(&self) -> &'static [&'static str] {
        match self {
            Copied::Text(_) => &TEXTS,
            Copied::Files(_) => &FILES,
        }
    }

    /// It in the form `name`.
    pub fn in_form(&self, name: &str) -> Vec<u8> {
        match self {
            Copied::Text(text) => text.as_bytes().to_vec(),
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
}

#[cfg(test)]
mod tests {
    use super::*;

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
