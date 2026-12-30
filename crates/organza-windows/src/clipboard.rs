//! The system's clipboard, for text and files, with an in-memory one for when it cannot be
//! opened: another program may hold it, or the session refuses it.

use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::time::Duration;
use std::{ptr, slice, thread};

use organza::{Clipboard, MemoryClipboard};

use crate::files::listed;
use crate::sys::Hwnd;
use crate::sys::win32::*;

/// How often the clipboard is asked for while another program holds it, and the wait between.
const TRIES: u32 = 6;
const WAIT: Duration = Duration::from_millis(5);

/// The clipboard that `run` gives the Ui.
pub(crate) struct SystemClipboard {
    /// The window that owns what is copied.
    window: Hwnd,
    memory: MemoryClipboard,
    /// The number of the system's clipboard when a copy stayed in memory. It is
    /// the newest for as long as nothing else was copied.
    kept_at: Option<u32>,
}

impl SystemClipboard {
    /// The system's clipboard, for `window`.
    pub(crate) fn of(window: Hwnd) -> SystemClipboard {
        SystemClipboard { window, memory: MemoryClipboard::default(), kept_at: None }
    }

    fn is_kept(&self) -> bool {
        self.kept_at.is_some_and(|at| at == GetClipboardSequenceNumber())
    }

    /// Puts `bytes` there in `format`. Returns the clipboard in memory when the system's takes nothing.
    fn put(&mut self, format: u16, bytes: &[u8]) -> Option<&mut MemoryClipboard> {
        let stored = Open::by(self.window).is_some_and(|open| open.put(format, bytes));
        self.kept_at = if stored { None } else { Some(GetClipboardSequenceNumber()) };
        (!stored).then_some(&mut self.memory)
    }
}

fn bytes_of(units: &[u16]) -> Vec<u8> {
    units.iter().flat_map(|unit| unit.to_ne_bytes()).collect()
}

impl Clipboard for SystemClipboard {
    fn read(&mut self) -> Option<String> {
        if self.is_kept() {
            return self.memory.read();
        }
        Open::by(self.window)?.text()
    }

    fn write(&mut self, text: &str) {
        if let Some(memory) = self.put(CF_UNICODETEXT, &bytes_of(&wide(text))) {
            memory.write(text);
        }
    }

    fn read_files(&mut self) -> Vec<PathBuf> {
        if self.is_kept() {
            return self.memory.read_files();
        }
        Open::by(self.window).map_or(Vec::new(), |open| open.files())
    }

    fn write_files(&mut self, files: &[PathBuf]) {
        // `DROPFILES`: where the paths begin, a point and a mark that do not matter here, and that they are UTF-16.
        const HEAD: [u32; 5] = [20, 0, 0, 0, 1];
        let mut list: Vec<u8> = HEAD.iter().flat_map(|number| number.to_ne_bytes()).collect();
        for file in files {
            list.extend(bytes_of(&file.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>()));
        }
        list.extend([0; 2]);
        if let Some(memory) = self.put(CF_HDROP, &list) {
            memory.write_files(files);
        }
    }
}

/// The system's clipboard while this program holds it.
struct Open;

impl Open {
    fn by(window: Hwnd) -> Option<Open> {
        for left in (0..TRIES).rev() {
            if OpenClipboard(window) != 0 {
                return Some(Open);
            }
            if left > 0 {
                thread::sleep(WAIT);
            }
        }
        None
    }

    fn text(&self) -> Option<String> {
        let memory = GetClipboardData(CF_UNICODETEXT.into());
        // SAFETY: the clipboard owns the memory and keeps it while it is open. No
        // more units are read than the memory has, and it is unlocked after the copy.
        unsafe {
            let start = GlobalLock(memory).cast::<u16>();
            if start.is_null() {
                return None;
            }
            let units = slice::from_raw_parts(start, GlobalSize(memory) / size_of::<u16>());
            let text = units.split(|unit| *unit == 0).next().map(String::from_utf16_lossy);
            GlobalUnlock(memory);
            text
        }
    }

    fn files(&self) -> Vec<PathBuf> {
        let list = GetClipboardData(CF_HDROP.into());
        // SAFETY: the clipboard owns the list and keeps it while it is open.
        if list.is_null() { Vec::new() } else { unsafe { listed(list) } }
    }

    /// Replaces what the clipboard holds. Returns whether that worked.
    fn put(&self, format: u16, bytes: &[u8]) -> bool {
        let memory = GlobalAlloc(GMEM_MOVEABLE, bytes.len());
        // SAFETY: the memory has room for all the bytes. It is freed here unless the
        // clipboard took it.
        unsafe {
            let start = GlobalLock(memory).cast::<u8>();
            if start.is_null() {
                GlobalFree(memory);
                return false;
            }
            ptr::copy_nonoverlapping(bytes.as_ptr(), start, bytes.len());
            GlobalUnlock(memory);
            let taken = EmptyClipboard() != 0 && !SetClipboardData(format.into(), memory).is_null();
            if !taken {
                GlobalFree(memory);
            }
            taken
        }
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        CloseClipboard();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;
    use crate::testing::{Place, passes_in_own_program, plain_window};

    #[test]
    fn text_is_copied_and_pasted_even_while_another_program_holds_the_clipboard() {
        let name = "clipboard::tests::text_is_copied_and_pasted_even_while_another_program_holds_the_clipboard";
        passes_in_own_program(name, Place::Station, || {
            let [mut own, mut other] = [(); 2].map(|()| SystemClipboard::of(plain_window(RECT::default())));
            // Programs of one user share the station, so something may be left there.
            assert_ne!(Open::by(own.window).map_or(0, |_open| EmptyClipboard()), 0);
            assert_eq!(own.read(), None, "nothing was copied yet");
            for text in ["", "Привет, 日本 😀\r\nline", "a"] {
                own.write(text);
                assert_eq!(other.read().as_deref(), Some(text));
            }
            let ((holds, held), (free, freed)) = (mpsc::channel(), mpsc::channel::<()>());
            let holder = thread::spawn(move || {
                let open = Open::by(plain_window(RECT::default())).expect("nobody holds it");
                holds.send(()).expect("the test waits");
                freed.recv().expect("the test says when");
                drop(open);
            });
            held.recv().expect("the other thread opened it");
            assert_eq!(other.read(), None);
            own.write("kept");
            assert_eq!(own.read().as_deref(), Some("kept"));
            free.send(()).expect("the other thread waits");
            holder.join().expect("it ends");
            assert_eq!(own.read().as_deref(), Some("kept"), "it is newer than what the system has");
            other.write("newer");
            assert_eq!(own.read().as_deref(), Some("newer"));
            let files = [r"C:\a b.txt", "C:\\Ёлка\\\u{1f384}.txt"].map(PathBuf::from);
            own.write_files(&files);
            assert_eq!((other.read_files(), other.read()), (files.to_vec(), None));
            other.write("text");
            assert_eq!((own.read_files(), own.read().as_deref()), (Vec::new(), Some("text")));
        });
    }
}
