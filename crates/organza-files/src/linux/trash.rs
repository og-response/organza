//! The Trash of the desktops: <https://specifications.freedesktop.org/trash-spec/latest/>. The one of the user is in
//! the home folder, and every other disk has one of its own. A note beside each file says where it came from and when.

use std::ffi::{OsStr, OsString};
use std::fs::{self, DirBuilder, File};
use std::io::{self, ErrorKind, Write};
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{DirBuilderExt, MetadataExt};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use super::sys::getuid;
use crate::unix::Held;

/// The most bytes that a name keeps in the Trash. A note is written under it with an ending, and 255 are the most.
const LONGEST: usize = 200;

pub(crate) fn trash(path: &Path) -> io::Result<PathBuf> {
    trash_in(&home_trash()?, path)
}

fn home_trash() -> io::Result<PathBuf> {
    let data = std::env::var_os("XDG_DATA_HOME").map(PathBuf::from).filter(|data| data.is_absolute());
    let data = data.or_else(|| Some(std::env::home_dir()?.join(".local/share")));
    Ok(data.ok_or_else(|| io::Error::new(ErrorKind::NotFound, "there is no home folder"))?.join("Trash"))
}

/// Puts `path` in the Trash `own`, or in that of its disk when it is on another one.
fn trash_in(own: &Path, path: &Path) -> io::Result<PathBuf> {
    let name = path.file_name().ok_or(ErrorKind::InvalidInput)?;
    let folder = path.parent().ok_or(ErrorKind::InvalidInput)?.canonicalize()?;
    let path = folder.join(name);
    let disk = |path: &Path| fs::metadata(path).map(|facts| facts.dev());
    let here = fs::symlink_metadata(&path)?.dev();
    if here != disk(&folder)? {
        return Err(io::Error::other("a disk cannot go to the Trash"));
    }
    // The Trash may not be there yet, and will be on the disk of what is.
    if own.ancestors().find_map(|above| disk(above).ok()) == Some(here) {
        return put(own, &path, &path);
    }
    let top = folder.ancestors().take_while(|above| disk(above).is_ok_and(|disk| disk == here)).last();
    let top = top.unwrap_or(&folder);
    let rest = path.strip_prefix(top).unwrap_or(&path);
    let user = getuid();
    // One for all users counts only if nobody can take from it what is another's.
    let shared = top.join(".Trash");
    if fs::symlink_metadata(&shared).is_ok_and(|facts| facts.is_dir() && facts.mode() & 0o1000 != 0)
        && let Ok(there) = put(&shared.join(user.to_string()), &path, rest)
    {
        return Ok(there);
    }
    put(&top.join(format!(".Trash-{user}")), &path, rest)
}

/// Puts `path` in the Trash at `trash`, with a note that it was at `place`.
fn put(trash: &Path, path: &Path, place: &Path) -> io::Result<PathBuf> {
    let (files, notes) = (trash.join("files"), trash.join("info"));
    for folder in [&files, &notes] {
        DirBuilder::new().recursive(true).mode(0o700).create(folder)?;
    }
    let facts = fs::symlink_metadata(trash)?;
    if !facts.is_dir() || facts.uid() != getuid() {
        return Err(io::Error::new(ErrorKind::PermissionDenied, "the Trash of the disk belongs to somebody else"));
    }
    let now = SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).map_or(0, |now| now.as_secs() as i64);
    let text = note(place, crate::local_time(now));
    let name = path.file_name().ok_or(ErrorKind::InvalidInput)?;
    for number in 1..100_000 {
        let name = free_name(name, number);
        let note = notes.join(note_name(&name));
        let mut file = match File::create_new(&note) {
            Err(error) if error.kind() == ErrorKind::AlreadyExists => continue,
            file => file?,
        };
        let there = files.join(&name);
        match file.write_all(text.as_bytes()).and_then(|()| crate::rename(path, &there)) {
            Ok(()) => return Ok(there),
            Err(error) => {
                let _ = fs::remove_file(&note);
                if error.kind() != ErrorKind::AlreadyExists {
                    return Err(error);
                }
            }
        }
    }
    Err(ErrorKind::AlreadyExists.into())
}

/// The name of the note of the file `name`.
fn note_name(name: &OsStr) -> OsString {
    OsString::from_vec([name.as_bytes(), b".trashinfo"].concat())
}

/// The name that a file gets when `number - 1` others have it: `a.txt`, `a.2.txt`.
fn free_name(name: &OsStr, number: u32) -> OsString {
    let bytes = name.as_bytes();
    if number == 1 && bytes.len() <= LONGEST {
        return name.into();
    }
    let dot = bytes.iter().rposition(|&byte| byte == b'.').filter(|&at| at > 0 && bytes.len() - at < 20);
    let (stem, ending) = bytes.split_at(dot.unwrap_or(bytes.len()));
    let mut end = stem.len().min(LONGEST - 30);
    // Not in the middle of a letter.
    while end < stem.len() && end > 0 && stem[end] & 0xc0 == 0x80 {
        end -= 1;
    }
    OsString::from_vec([&stem[..end], format!(".{number}").as_bytes(), ending].concat())
}

/// The note beside a file that was at `place` and went at `now`, in seconds of the user's clock.
fn note(place: &Path, now: i64) -> String {
    let mut path = String::new();
    for &byte in place.as_os_str().as_bytes() {
        if byte.is_ascii_alphanumeric() || b"/-_.~".contains(&byte) {
            path.push(byte.into());
        } else {
            path.push_str(&format!("%{byte:02X}"));
        }
    }
    let (year, month, day) = date(now.div_euclid(86_400));
    let (hour, minute, second) = (now / 3600 % 24, now / 60 % 60, now % 60);
    format!("[Trash Info]\nPath={path}\nDeletionDate={year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}\n")
}

/// The year, the month and the day that is `days` after the first of 1970.
fn date(days: i64) -> (i64, i64, i64) {
    // Counted from the first of March of the year 0, so that the day that some years have more is the last.
    let days = days + 719_468;
    let (era, day) = (days.div_euclid(146_097), days.rem_euclid(146_097));
    let year = (day - day / 1460 + day / 36_524 - day / 146_096) / 365;
    let day = day - (365 * year + year / 4 - year / 100);
    let month = (5 * day + 2) / 153;
    let first = (153 * month + 2) / 5;
    let (month, next) = if month < 10 { (month + 3, 0) } else { (month - 9, 1) };
    (year + era * 400 + next, month, day - first + 1)
}

/// Removes the note of a file that was at `path` in a Trash and is there no more.
pub(crate) fn forget(path: &Path) {
    if let Some((trash, note)) = note_of(path) {
        let _ = fs::remove_file(trash.join("info").join(note));
    }
}

/// The same, where the folder that the file was in is `files`, which is open.
pub(crate) fn forget_within(files: &Held, path: &Path) {
    let open = |folder: &Held, name: &str| folder.open(name.as_ref()).ok().flatten();
    let info = || open(&open(files, "..")?, "info");
    if let Some(((_, note), info)) = note_of(path).and_then(|note| Some((note, info()?))) {
        let _ = info.remove(&note, false);
    }
}

/// The Trash that `path` is in, and the name of the note there.
fn note_of(path: &Path) -> Option<(&Path, OsString)> {
    let trash = path.parent().filter(|files| files.ends_with("files")).and_then(Path::parent);
    // `Trash`, `.Trash-1000` and `.Trash/1000`.
    let is_named = |name: &OsStr| name == "Trash" || name.as_bytes().starts_with(b".Trash");
    let trash = trash.filter(|trash| trash.iter().rev().take(2).any(is_named));
    trash.zip(path.file_name().map(note_name))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::list::tests::Scratch;

    #[test]
    fn a_file_goes_to_the_trash_with_a_note_and_comes_back_without_one() {
        let dir = Scratch::new();
        let own = dir.0.join("data/Trash");
        let place = dir.0.canonicalize().unwrap().join("50% ёж.txt");
        for text in ["one", "two"] {
            dir.write("50% ёж.txt", text);
            trash_in(&own, &place).unwrap();
        }
        let read = |name: &str| fs::read_to_string(own.join(name)).unwrap();
        assert_eq!((read("files/50% ёж.txt"), read("files/50% ёж.2.txt")), ("one".into(), "two".into()));
        let note = read("info/50% ёж.2.txt.trashinfo");
        let path = note.lines().nth(1).unwrap();
        assert!(note.starts_with("[Trash Info]\nPath=/") && path.ends_with("/50%25%20%D1%91%D0%B6.txt"), "{note}");
        assert_eq!(fs::metadata(&own).unwrap().mode() & 0o777, 0o700);
        crate::rename(&own.join("files/50% ёж.txt"), &place).unwrap();
        assert!(place.exists() && !own.join("info/50% ёж.txt.trashinfo").exists());
        assert!(own.join("info/50% ёж.2.txt.trashinfo").exists());
        assert_eq!(trash_in(&own, &dir.0.join("gone")).unwrap_err().kind(), ErrorKind::NotFound);
        assert_eq!(fs::read_dir(own.join("info")).unwrap().count(), 1);
        assert!(crate::delete(&own.join("files/50% ёж.2.txt"), &mut |_, _| true));
        assert_eq!(fs::read_dir(own.join("info")).unwrap().count(), 0);
    }

    #[test]
    fn another_disk_has_a_trash_of_its_own() {
        let (dir, disk) = (Scratch::new(), Path::new("/dev/shm"));
        let id = |path: &Path| fs::metadata(path).map(|facts| facts.dev()).ok();
        let file = disk.join(format!("organza-files-{}", std::process::id()));
        if id(disk) == id(&dir.0) || fs::write(&file, "text").is_err() {
            return;
        }
        let there = trash_in(&dir.0.join("Trash"), &file).unwrap();
        assert!(!file.exists() && there.starts_with(disk), "{}", there.display());
        crate::rename(&there, &file).unwrap();
        fs::remove_file(&file).unwrap();
        let trash = there.parent().and_then(Path::parent).unwrap();
        for folder in [trash.join("files"), trash.join("info"), trash.into()] {
            // Something of the user's may be in it.
            let _ = fs::remove_dir(folder);
        }
    }

    #[test]
    fn names_in_the_trash_are_not_too_long_and_dates_are_right() {
        let long = "ё".repeat(120) + ".txt";
        let short = free_name(OsStr::new(&long), 1).into_string().unwrap();
        assert!(short.len() <= LONGEST && short.ends_with("ё.1.txt"), "{short}");
        assert_eq!(free_name(OsStr::new(".profile"), 3), ".profile.3");
        let days = [(0, (1970, 1, 1)), (11_016, (2000, 2, 29)), (11_017, (2000, 3, 1)), (20_816, (2026, 12, 29))];
        for (day, right) in days {
            assert_eq!(date(day), right);
        }
        assert!(note(Path::new("/a"), 86_399).ends_with("DeletionDate=1970-01-01T23:59:59\n"));
    }
}
