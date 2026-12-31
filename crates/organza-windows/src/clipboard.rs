//! The system's clipboard, for text, files and pictures, with an in-memory one for when it cannot be
//! opened: another program may hold it, or the session refuses it.

use std::os::windows::ffi::OsStrExt;
use std::path::PathBuf;
use std::time::Duration;
use std::{ptr, slice, thread};

use organza::{Clipboard, MemoryClipboard};

use crate::decode::decode_image;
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

    /// Puts one thing there, in each of `forms`. Returns the clipboard in memory when the system's takes nothing.
    fn put(&mut self, forms: &[(u32, &[u8])]) -> Option<&mut MemoryClipboard> {
        let stored = Open::by(self.window).is_some_and(|open| open.put(forms));
        self.kept_at = if stored { None } else { Some(GetClipboardSequenceNumber()) };
        (!stored).then_some(&mut self.memory)
    }
}

/// The format of the bytes of a PNG file, as browsers, Office and the tool for pictures of the screen name it.
fn png_format() -> u32 {
    // SAFETY: the name is a text that ends with a 0.
    unsafe { RegisterClipboardFormatW(wide("PNG").as_ptr()) }
}

/// The length of the smallest head of a picture without the head of a file.
const DIB_HEAD: usize = 40;

/// The pixels of a PNG file as older programs want them, on white, as they know nothing of what can be seen through.
fn dib_of(png: &[u8]) -> Option<Vec<u8>> {
    let image = decode_image(png)?;
    let mut dib = Vec::with_capacity(DIB_HEAD + image.pixels.len());
    // `BITMAPINFOHEADER`: its length and the sides, one plane of 32 bits, not packed, and five numbers that may be 0.
    for number in [DIB_HEAD as u32, image.width, image.height, 1 | 32 << 16] {
        dib.extend(number.to_le_bytes());
    }
    dib.resize(DIB_HEAD, 0);
    // The rows go from the bottom up.
    for row in image.pixels.chunks_exact(4 * image.width as usize).rev() {
        for &[r, g, b, a] in row.as_chunks().0 {
            dib.extend([b, g, r].map(|part: u8| part.saturating_add(255 - a)));
            dib.push(255);
        }
    }
    Some(dib)
}

/// The BMP file of a picture that lacks the head of the file.
fn bmp_of(dib: &[u8]) -> Option<Vec<u8>> {
    const FILE_HEAD: usize = 14;
    const MASKS: u32 = 3;
    const MASKS_WITH_ALPHA: u32 = 6;
    let number = |at: usize| dib.get(at..at + 4)?.try_into().ok().map(u32::from_le_bytes);
    let (head, depth, packed, used) = (number(0)? as usize, number(12)? >> 16, number(16)?, number(32)? as usize);
    if head < DIB_HEAD {
        return None;
    }
    let masks = match packed {
        MASKS if head == DIB_HEAD => 12,
        MASKS_WITH_ALPHA if head == DIB_HEAD => 16,
        _ => 0,
    };
    let colours = if used == 0 && depth <= 8 { 1 << depth } else { used };
    let pixels = colours.checked_mul(4)?.checked_add(FILE_HEAD + head + masks)?;
    let length = FILE_HEAD + dib.len();
    if pixels > length {
        return None;
    }
    let mut file = Vec::with_capacity(length);
    file.extend(b"BM");
    for number in [length, 0, pixels] {
        file.extend(u32::try_from(number).ok()?.to_le_bytes());
    }
    file.extend(dib);
    Some(file)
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
        if let Some(memory) = self.put(&[(CF_UNICODETEXT.into(), &bytes_of(&wide(text)))]) {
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
        if let Some(memory) = self.put(&[(CF_HDROP.into(), &list)]) {
            memory.write_files(files);
        }
    }

    fn read_picture(&mut self) -> Option<Vec<u8>> {
        if self.is_kept() {
            return self.memory.read_picture();
        }
        let open = Open::by(self.window)?;
        open.bytes(png_format()).or_else(|| bmp_of(&open.bytes(CF_DIB.into())?))
    }

    fn write_picture(&mut self, png: &[u8]) {
        let dib = dib_of(png);
        let forms: Vec<_> =
            [(png_format(), png)].into_iter().chain(dib.as_deref().map(|dib| (CF_DIB.into(), dib))).collect();
        if let Some(memory) = self.put(&forms) {
            memory.write_picture(png);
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

    /// What it has in `format`.
    fn bytes(&self, format: u32) -> Option<Vec<u8>> {
        let memory = GetClipboardData(format);
        // SAFETY: the clipboard owns the memory and keeps it while it is open. No
        // more is read than the memory has, and it is unlocked after the copy.
        unsafe {
            let start = GlobalLock(memory).cast::<u8>();
            if start.is_null() {
                return None;
            }
            let bytes = slice::from_raw_parts(start, GlobalSize(memory)).to_vec();
            GlobalUnlock(memory);
            Some(bytes)
        }
    }

    fn text(&self) -> Option<String> {
        let bytes = self.bytes(CF_UNICODETEXT.into())?;
        let units = bytes.as_chunks().0.iter().map(|unit| u16::from_ne_bytes(*unit));
        let units: Vec<_> = units.take_while(|unit| *unit != 0).collect();
        Some(String::from_utf16_lossy(&units))
    }

    fn files(&self) -> Vec<PathBuf> {
        let list = GetClipboardData(CF_HDROP.into());
        // SAFETY: the clipboard owns the list and keeps it while it is open.
        if list.is_null() { Vec::new() } else { unsafe { listed(list) } }
    }

    /// Replaces what the clipboard holds with one thing in some forms, the best first. Returns whether it took the first.
    fn put(&self, forms: &[(u32, &[u8])]) -> bool {
        if EmptyClipboard() == 0 {
            return false;
        }
        let mut taken = forms.iter().map(|(format, bytes)| self.add(*format, bytes));
        let first = taken.next().unwrap_or(false);
        taken.for_each(drop);
        first
    }

    fn add(&self, format: u32, bytes: &[u8]) -> bool {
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
            let taken = !SetClipboardData(format, memory).is_null();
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

    use organza::Image;

    use super::*;
    use crate::decode::encode_png;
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

    #[test]
    fn a_picture_is_copied_and_pasted_also_by_programs_that_know_no_png() {
        let name = "clipboard::tests::a_picture_is_copied_and_pasted_also_by_programs_that_know_no_png";
        passes_in_own_program(name, Place::Station, || {
            let [mut own, mut other] = [(); 2].map(|()| SystemClipboard::of(plain_window(RECT::default())));
            let red_over_clear_and_half_blue = vec![255, 0, 0, 255, 0, 0, 0, 0, 0, 0, 128, 128, 9, 8, 7, 255];
            let image = Image::new(1, 4, red_over_clear_and_half_blue).expect("four pixels");
            let png = encode_png(&image).expect("a small picture");
            own.write_picture(&png);
            assert_eq!(other.read_picture().map(|bytes| bytes[..png.len()].to_vec()), Some(png.clone()));
            assert_eq!((other.read(), other.read_files()), (None, Vec::new()));
            let dib = Open::by(own.window).and_then(|open| open.bytes(CF_DIB.into())).expect("the older form");
            assert!(Open::by(own.window).is_some_and(|open| open.put(&[(CF_DIB.into(), &dib)])));
            let bmp = other.read_picture().expect("it has the older form alone");
            let seen = decode_image(&bmp).expect("a BMP file");
            let on_white = [255, 0, 0, 255, 255, 255, 255, 255, 127, 127, 255, 255, 9, 8, 7, 255];
            assert_eq!((seen.width, seen.height, &seen.pixels[..]), (1, 4, &on_white[..]));
            own.write("text");
            assert_eq!(other.read_picture(), None);
        });
    }

    #[test]
    fn the_head_of_a_file_says_where_the_pixels_begin() {
        let dib = |head: u32, depth: u32, packed: u32, used: u32| {
            let mut dib = vec![0; 2000];
            for (at, number) in [(0, head), (12, 1 | depth << 16), (16, packed), (32, used)] {
                dib[at..at + 4].copy_from_slice(&number.to_le_bytes());
            }
            bmp_of(&dib).map(|file| (file.len(), u32::from_le_bytes([file[10], file[11], file[12], file[13]])))
        };
        assert_eq!(dib(40, 32, 0, 0), Some((2014, 54)));
        assert_eq!(dib(40, 32, 3, 0), Some((2014, 66)));
        assert_eq!(dib(40, 32, 6, 0), Some((2014, 70)));
        assert_eq!(dib(124, 32, 3, 0), Some((2014, 138)));
        assert_eq!(dib(40, 8, 0, 0), Some((2014, 54 + 1024)));
        assert_eq!(dib(40, 8, 0, 2), Some((2014, 62)));
        assert_eq!([dib(12, 24, 0, 0), dib(40, 8, 0, u32::MAX), dib(40, 8, 0, 500)], [None; 3]);
        assert_eq!(bmp_of(&[40, 0, 0]), None);
    }
}
