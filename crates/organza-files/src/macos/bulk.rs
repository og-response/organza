//! `getattrlistbulk`: the names and the facts of many files in one call.

use std::ffi::OsStr;
use std::fs::{self, File};
use std::io;
use std::mem::{size_of, size_of_val};
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::OpenOptionsExt;
use std::path::Path;

use super::sys::*;
use crate::Entry;
use crate::list::{leads_to_folder, seconds};
use crate::unix::O_DIRECTORY;

/// The facts that are asked for.
const COMMON: u32 =
    ATTR_CMN_RETURNED_ATTRS | ATTR_CMN_ERROR | ATTR_CMN_NAME | ATTR_CMN_OBJTYPE | ATTR_CMN_MODTIME | ATTR_CMN_FLAGS;

/// Reads the folder at `path`. False when it cannot be read this way; then
/// nothing was pushed.
pub(crate) fn read(path: &Path, push: &mut dyn FnMut(Entry)) -> io::Result<bool> {
    // Without the flag, opening a pipe waits for one who writes to it.
    let folder = File::options().read(true).custom_flags(O_DIRECTORY).open(path)?;
    let mut wanted = attrlist {
        bitmapcount: ATTR_BIT_MAP_COUNT,
        reserved: 0,
        commonattr: COMMON,
        volattr: 0,
        dirattr: ATTR_DIR_MOUNTSTATUS,
        fileattr: ATTR_FILE_DATALENGTH,
        forkattr: 0,
    };
    let mut buffer = vec![0u64; 32 << 10];
    let mut first = true;
    loop {
        // SAFETY: the list is whole and the length is that of the buffer.
        let count = unsafe {
            let size = size_of_val(&buffer[..]);
            getattrlistbulk(folder.as_raw_fd(), &mut wanted, buffer.as_mut_ptr().cast(), size, 0)
        };
        match count {
            0 => return Ok(true),
            1.. => {}
            _ => {
                let error = io::Error::last_os_error();
                match error.raw_os_error() {
                    _ if error.kind() == io::ErrorKind::Interrupted => continue,
                    Some(ENOTSUP | EINVAL | EACCES) if first => return Ok(false),
                    _ => return Err(error),
                }
            }
        }
        first = false;
        // SAFETY: any eight bytes make a u64 and any byte is a u8, and the bytes are those of the buffer.
        let mut rest = unsafe { std::slice::from_raw_parts(buffer.as_ptr().cast::<u8>(), size_of_val(&buffer[..])) };
        for _ in 0..count {
            let Some((entry, next)) = split(rest) else { break };
            rest = next;
            if let Some(facts) = parse(entry) {
                facts.push(path, push);
            }
        }
    }
}

/// Cuts the first entry off. It starts with its length.
fn split(bytes: &[u8]) -> Option<(&[u8], &[u8])> {
    let length = u32::from_ne_bytes(*bytes.first_chunk()?);
    bytes.split_at_checked(length as usize)
}

/// What the system says of a file.
#[derive(Debug, PartialEq)]
struct Facts<'a> {
    /// The bytes of its name. A disk of another system may have any.
    name: &'a [u8],
    kind: u32,
    modified: i64,
    flags: u32,
    /// For a folder, whether a disk is mounted on it.
    mount: u32,
    size: i64,
}

impl Facts<'_> {
    /// Gives the entry to `push`, with a name that is not UTF-8 as `std` shows it.
    fn push(&self, parent: &Path, push: &mut dyn FnMut(Entry)) {
        let (name, on_disk) = (String::from_utf8_lossy(self.name), OsStr::from_bytes(self.name));
        let link = self.kind == VLNK;
        // Where a disk is mounted, and in the root, the time is that of the folder underneath, which nobody sees.
        let covered = self.mount & DIR_MNTSTATUS_MNTPOINT != 0 || self.flags & SF_FIRMLINK != 0;
        let seen = || fs::metadata(parent.join(on_disk)).and_then(|facts| facts.modified());
        push(Entry {
            name: &name,
            folder: self.kind == VDIR || link && leads_to_folder(parent, on_disk),
            link,
            hidden: name.starts_with('.') || self.flags & UF_HIDDEN != 0,
            size: self.size as u64,
            modified: covered.then(seen).and_then(Result::ok).map_or(self.modified, seconds),
        });
    }
}

/// Reads an entry: its length, the attributes it has, and those attributes in
/// the order of their bits. None for one that has gone in the meantime.
fn parse(entry: &[u8]) -> Option<Facts<'_>> {
    let mut fields = Fields { entry, at: size_of::<u32>() };
    let [common, _, folder, file, _] = [(); 5].map(|()| fields.number());
    let (common, folder, file) = (common?, folder?, file?);
    let has = |attribute| common & attribute != 0;
    if has(ATTR_CMN_ERROR) && fields.number()? == ENOENT || !has(ATTR_CMN_NAME) {
        return None;
    }
    Some(Facts {
        name: fields.text()?,
        kind: if has(ATTR_CMN_OBJTYPE) { fields.number()? } else { 0 },
        modified: if has(ATTR_CMN_MODTIME) { fields.time()? } else { 0 },
        flags: if has(ATTR_CMN_FLAGS) { fields.number()? } else { 0 },
        mount: if folder & ATTR_DIR_MOUNTSTATUS != 0 { fields.number()? } else { 0 },
        size: if file & ATTR_FILE_DATALENGTH != 0 { fields.long()? } else { 0 },
    })
}

/// Takes the fields of an entry one after another.
struct Fields<'a> {
    entry: &'a [u8],
    at: usize,
}

impl<'a> Fields<'a> {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let bytes = self.entry.get(self.at..)?.first_chunk()?;
        self.at += N;
        Some(*bytes)
    }

    fn number(&mut self) -> Option<u32> {
        self.take().map(u32::from_ne_bytes)
    }

    fn long(&mut self) -> Option<i64> {
        self.take().map(i64::from_ne_bytes)
    }

    /// The seconds of a time. The nanoseconds are left out.
    fn time(&mut self) -> Option<i64> {
        let seconds = self.long();
        self.long().and(seconds)
    }

    /// A text that lies behind the fields: how far from here, and its length with the 0 at its end.
    fn text(&mut self) -> Option<&'a [u8]> {
        let from = self.at;
        let (offset, length) = (self.number()? as usize, self.number()? as usize);
        self.entry.get(from + offset..)?.get(..length.checked_sub(1)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The facts of a file by their bits, each with its bytes, as the system lays them out.
    struct Raw {
        common: Vec<(u32, Vec<u8>)>,
        mount: Option<u32>,
        size: Option<i64>,
        name: Vec<u8>,
    }

    /// A file named `name` with all its facts: 7 bytes long, hidden by its flag, changed in second -5.
    fn file(name: &[u8]) -> Raw {
        let time = [(-5i64).to_ne_bytes(), 999_999_999i64.to_ne_bytes()].concat();
        let common = vec![
            (ATTR_CMN_ERROR, 0u32.to_ne_bytes().to_vec()),
            (ATTR_CMN_NAME, vec![0; 8]),
            (ATTR_CMN_OBJTYPE, 1u32.to_ne_bytes().to_vec()),
            (ATTR_CMN_MODTIME, time),
            (ATTR_CMN_FLAGS, UF_HIDDEN.to_ne_bytes().to_vec()),
        ];
        Raw { common, mount: None, size: Some(7), name: name.to_vec() }
    }

    impl Raw {
        /// The fact `bit` is `value` here.
        fn with(mut self, bit: u32, value: u32) -> Raw {
            self.common.iter_mut().filter(|(b, _)| *b == bit).for_each(|(_, v)| *v = value.to_ne_bytes().to_vec());
            self
        }

        fn without(mut self, bits: u32) -> Raw {
            self.common.retain(|(bit, _)| bits & bit == 0);
            self
        }

        fn bytes(&self) -> Vec<u8> {
            let has = self.common.iter().fold(ATTR_CMN_RETURNED_ATTRS, |has, (bit, _)| has | bit);
            let folder = if self.mount.is_some() { ATTR_DIR_MOUNTSTATUS } else { 0 };
            let file = if self.size.is_some() { ATTR_FILE_DATALENGTH } else { 0 };
            let mut out: Vec<u8> = [0, has, 0, folder, file, 0].iter().flat_map(|n: &u32| n.to_ne_bytes()).collect();
            let mut name_at = None;
            for (bit, value) in &self.common {
                if *bit == ATTR_CMN_NAME {
                    name_at = Some(out.len());
                }
                out.extend(value);
            }
            out.extend(self.mount.iter().flat_map(|mount| mount.to_ne_bytes()));
            out.extend(self.size.iter().flat_map(|size| size.to_ne_bytes()));
            if let Some(at) = name_at {
                let (offset, length) = ((out.len() - at) as u32, self.name.len() as u32 + 1);
                out[at..at + 4].copy_from_slice(&offset.to_ne_bytes());
                out[at + 4..at + 8].copy_from_slice(&length.to_ne_bytes());
            }
            out.extend(&self.name);
            out.push(0);
            // The system starts every entry at a multiple of eight.
            out.resize(out.len().next_multiple_of(8), 0);
            let length = out.len() as u32;
            out[..4].copy_from_slice(&length.to_ne_bytes());
            out
        }
    }

    /// What `raw` is listed as: its name, whether it is a folder and hidden, and its size and time.
    fn listed(raw: &Raw) -> Option<(String, bool, bool, u64, i64)> {
        let mut found = None;
        parse(&raw.bytes())?.push(Path::new("/no/such/folder"), &mut |e| {
            found = Some((e.name.to_string(), e.folder, e.hidden, e.size, e.modified));
        });
        found
    }

    #[test]
    fn a_name_that_is_not_utf_8_is_listed_as_std_shows_it() {
        for name in [&b"caf\xe9.txt"[..], b"\xff", b"\xd0", b"a\xf0\x9f\x98", "Ёлка.txt".as_bytes()] {
            let std = OsStr::from_bytes(name).to_string_lossy().into_owned();
            assert_eq!(listed(&file(name)).expect("it is there").0, std);
        }
        assert_eq!(listed(&file(b"caf\xe9.txt")).unwrap().0, "caf\u{fffd}.txt");
        // A link of such a name is looked up by its bytes, and this one leads nowhere.
        assert!(!listed(&file(b"\xe9").with(ATTR_CMN_OBJTYPE, VLNK)).unwrap().1);
    }

    #[test]
    fn the_facts_that_a_file_has_are_read_and_those_it_has_not_are_nothing() {
        let all = |name: &str, folder, hidden, size, modified| Some((name.to_string(), folder, hidden, size, modified));
        assert_eq!(listed(&file(b"a")), all("a", false, true, 7, -5));
        assert_eq!(listed(&file(b"a").without(ATTR_CMN_FLAGS | ATTR_CMN_MODTIME)), all("a", false, false, 7, 0));
        assert_eq!(listed(&file(b".a").without(ATTR_CMN_FLAGS)), all(".a", false, true, 7, -5));
        let folder = |mount| {
            let raw = file(b"sub").with(ATTR_CMN_OBJTYPE, VDIR).with(ATTR_CMN_FLAGS, 0);
            Raw { mount: Some(mount), size: None, ..raw }
        };
        assert_eq!(listed(&folder(0)), all("sub", true, false, 0, -5));
        // The disk on this one is not there to be asked for its time.
        assert_eq!(listed(&folder(DIR_MNTSTATUS_MNTPOINT)), all("sub", true, false, 0, -5));
    }

    #[test]
    fn a_file_that_went_and_bytes_that_make_no_sense_are_left_out() {
        assert_eq!(listed(&file(b"a").with(ATTR_CMN_ERROR, ENOENT)), None);
        assert_eq!(listed(&file(b"a").without(ATTR_CMN_NAME)), None);
        let whole = file(b"name").bytes();
        for end in 0..whole.len() {
            // A piece of an entry is nothing, or the whole of it but for the zeros at its end.
            assert!(parse(&whole[..end]).is_none_or(|facts| Some(facts) == parse(&whole)), "{end}");
        }
    }

    #[test]
    fn a_file_that_the_system_only_names_is_listed_with_nothing_else() {
        let facts = ATTR_CMN_OBJTYPE | ATTR_CMN_MODTIME | ATTR_CMN_FLAGS;
        let denied = Raw { size: None, ..file(b"a").with(ATTR_CMN_ERROR, EACCES as u32).without(facts) };
        assert_eq!(listed(&denied), Some(("a".to_string(), false, false, 0, 0)));
    }

    #[test]
    fn the_entries_of_an_answer_follow_each_other() {
        let answer = [file(b"one").bytes(), file(b"\xe9").bytes(), file(b"three").bytes()].concat();
        let (mut rest, mut names) = (&answer[..], Vec::new());
        while let Some((entry, next)) = split(rest) {
            names.push(parse(entry).unwrap().name);
            rest = next;
        }
        assert_eq!(names, [&b"one"[..], b"\xe9", b"three"]);
        assert_eq!(split(&answer[..10]), None);
    }
}
