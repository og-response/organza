//! The disks and the folders of the user, and opening files.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::{Disk, UserFolder};

/// The system names its own disk in `/Volumes` too, with a link to the root.
pub(crate) fn disks() -> Vec<Disk> {
    let all = fs::read_dir("/Volumes").into_iter().flatten().flatten();
    let mut disks: Vec<_> = all
        .filter(|disk| !disk.file_name().as_encoded_bytes().starts_with(b"."))
        .filter_map(|disk| {
            let is_root = fs::read_link(disk.path()).is_ok_and(|there| there == Path::new("/"));
            let path = if is_root { "/".into() } else { disk.path() };
            let name = disk.file_name().to_string_lossy().into_owned();
            path.is_dir().then_some(Disk { name, path })
        })
        .collect();
    if !disks.iter().any(|disk| disk.path == Path::new("/")) {
        disks.push(Disk { name: "Macintosh HD".into(), path: "/".into() });
    }
    disks.sort_by_key(|disk| (disk.path != Path::new("/"), disk.name.to_lowercase()));
    disks
}

/// The Finder shows these names in the language of the user. On the disk they are the same everywhere.
pub(crate) fn user_folder(which: UserFolder) -> Option<PathBuf> {
    let name = match which {
        UserFolder::Desktop => "Desktop",
        UserFolder::Documents => "Documents",
        UserFolder::Downloads => "Downloads",
        UserFolder::Pictures => "Pictures",
    };
    Some(std::env::home_dir()?.join(name))
}

pub(crate) fn open(files: &[PathBuf]) -> io::Result<()> {
    if files.is_empty() {
        return Ok(());
    }
    let files = files.iter().map(std::path::absolute).collect::<io::Result<Vec<_>>>()?;
    let opened = Command::new("/usr/bin/open").args(files).output()?;
    if opened.status.success() {
        return Ok(());
    }
    let why = String::from_utf8_lossy(&opened.stderr);
    Err(io::Error::other(why.trim().lines().next().unwrap_or("the system did not open it").to_string()))
}
