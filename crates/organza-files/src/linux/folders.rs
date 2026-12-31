//! The disks and the folders of the user as the desktops know them, and opening files.

use std::fs;
use std::io::{self, ErrorKind};
use std::os::unix::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::thread;
use std::time::Duration;

use crate::{Disk, UserFolder};

pub(crate) fn disks() -> Vec<Disk> {
    let mut disks = vec![Disk { name: "File System".into(), path: "/".into() }];
    disks.extend(from_mounts(&fs::read("/proc/self/mounts").unwrap_or_default()));
    disks
}

/// The disks where the desktops and people put theirs, from the table of the kernel. All else in it is the system's.
fn from_mounts(table: &[u8]) -> Vec<Disk> {
    let mut disks: Vec<Disk> = Vec::new();
    for line in table.split(|&byte| byte == b'\n') {
        let Some(path) = line.split(|&byte| byte == b' ').nth(1) else { continue };
        let path = PathBuf::from(std::ffi::OsString::from_vec(unwritten(path)));
        let is_one = ["/media", "/run/media", "/mnt"].iter().any(|above| path.starts_with(above));
        if let Some(name) = path.file_name().filter(|_| is_one && !disks.iter().any(|disk| disk.path == path)) {
            disks.push(Disk { name: name.to_string_lossy().into_owned(), path });
        }
    }
    disks.sort_by_key(|disk| disk.name.to_lowercase());
    disks
}

/// The table writes a space, a tab, a line end and a `\` as a `\` with three digits.
pub(super) fn unwritten(path: &[u8]) -> Vec<u8> {
    let (mut out, mut at) = (Vec::with_capacity(path.len()), 0);
    while at < path.len() {
        let digits = path.get(at + 1..at + 4).filter(|_| path[at] == b'\\');
        let code = digits.and_then(|digits| u8::from_str_radix(std::str::from_utf8(digits).ok()?, 8).ok());
        out.push(code.unwrap_or(path[at]));
        at += if code.is_some() { 4 } else { 1 };
    }
    out
}

pub(crate) fn user_folder(which: UserFolder) -> Option<PathBuf> {
    let (key, name) = match which {
        UserFolder::Desktop => ("XDG_DESKTOP_DIR", "Desktop"),
        UserFolder::Documents => ("XDG_DOCUMENTS_DIR", "Documents"),
        UserFolder::Downloads => ("XDG_DOWNLOAD_DIR", "Downloads"),
        UserFolder::Pictures => ("XDG_PICTURES_DIR", "Pictures"),
    };
    let home = std::env::home_dir()?;
    let config = std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).filter(|config| config.is_absolute());
    let text = fs::read_to_string(config.unwrap_or_else(|| home.join(".config")).join("user-dirs.dirs"));
    let own = match from_settings(&text.unwrap_or_default(), key, &home) {
        Some(path) => path,
        None => Some(home.join(name)),
    };
    own.filter(|path| path.is_dir())
}

/// What the settings of the desktops say of a folder. One that is the home folder itself is turned off there.
fn from_settings(text: &str, key: &str, home: &Path) -> Option<Option<PathBuf>> {
    let own = |line: &str| line.trim().strip_prefix(key)?.strip_prefix('=')?.trim().strip_prefix('"').map(String::from);
    let value = text.lines().filter_map(own).next_back()?;
    let value = value.strip_suffix('"')?.replace('\\', "");
    let path = match value.strip_prefix("$HOME") {
        Some(rest) => home.join(rest.trim_start_matches('/')),
        None => value.into(),
    };
    Some((path.is_absolute() && path.components().ne(home.components())).then_some(path))
}

pub(crate) fn open(files: &[PathBuf]) -> io::Result<()> {
    files.iter().try_for_each(|file| open_one(file))
}

fn open_one(file: &Path) -> io::Result<()> {
    let none = || io::Error::new(ErrorKind::NotFound, "there is no program for it");
    let file = std::path::absolute(file)?;
    let opener = Command::new("xdg-open").arg(file).stdin(Stdio::null()).stdout(Stdio::null()).spawn();
    let mut opener = opener.map_err(|error| if error.kind() == ErrorKind::NotFound { none() } else { error })?;
    // It ends at once when it has asked a program or found none, but with the program when it is the one to run it.
    for _ in 0..20 {
        if let Some(ended) = opener.try_wait()? {
            return if ended.success() { Ok(()) } else { Err(none()) };
        }
        thread::sleep(Duration::from_millis(50));
    }
    thread::spawn(move || opener.wait());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_disks_of_people_are_found_in_the_table() {
        let table = br"proc /proc proc rw 0 0
/dev/sda1 / ext4 rw 0 0
/dev/sdb1 /run/media/me/My\040Stick vfat rw 0 0
tmpfs /run tmpfs rw 0 0
/dev/sdc1 /mnt/data ext4 rw 0 0
/dev/sdc1 /mnt/data ext4 rw 0 0
/dev/sdd1 /mnt ext4 rw 0 0
/dev/sde1 /mntx ext4 rw 0 0
";
        let found: Vec<_> = from_mounts(table).into_iter().map(|disk| (disk.name, disk.path)).collect();
        let right = [("data", "/mnt/data"), ("mnt", "/mnt"), ("My Stick", "/run/media/me/My Stick")];
        assert_eq!(found, right.map(|(name, path)| (name.into(), path.into())));
    }

    #[test]
    fn the_folders_of_the_user_are_where_the_settings_say() {
        let text = "# XDG_DESKTOP_DIR=\"/no\"\nXDG_DESKTOP_DIR=\"$HOME/Рабочий стол\"\nXDG_DOWNLOAD_DIR=\"/data/in\"\n\
                    XDG_PICTURES_DIR=\"$HOME/\"\n";
        let own = |key| from_settings(text, key, Path::new("/home/me"));
        assert_eq!(own("XDG_DESKTOP_DIR"), Some(Some("/home/me/Рабочий стол".into())));
        assert_eq!(own("XDG_DOWNLOAD_DIR"), Some(Some("/data/in".into())));
        assert_eq!(own("XDG_PICTURES_DIR"), Some(None));
        assert_eq!(own("XDG_DOCUMENTS_DIR"), None);
    }
}
