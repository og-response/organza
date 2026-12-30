//! Lists of files as programs of a desktop give them to each other: `text/uri-list`.

use std::path::{Path, PathBuf};

use crate::dbus::percent_decoded;

/// The path of a file from its address, such as `file:///home/me/a%20b.txt`.
pub fn path(uri: &str) -> Option<PathBuf> {
    let place = uri.strip_prefix("file://")?;
    // A host may stand before the path. Only this computer has files.
    let bytes = percent_decoded(&place[place.find('/')?..]);
    #[cfg(unix)]
    return Some(std::os::unix::ffi::OsStringExt::from_vec(bytes)).map(|path: std::ffi::OsString| path.into());
    #[cfg(not(unix))]
    String::from_utf8(bytes).ok().map(PathBuf::from)
}

/// The address of the file at `path`.
#[cfg_attr(not(target_os = "linux"), expect(dead_code, reason = "only a window of Linux gives one"))]
pub fn of(path: &Path) -> String {
    let mut uri = String::from("file://");
    for &byte in path.as_os_str().as_encoded_bytes() {
        if byte.is_ascii_alphanumeric() || b"/-_.~".contains(&byte) {
            uri.push(byte.into());
        } else {
            uri.push_str(&format!("%{byte:02X}"));
        }
    }
    uri
}

/// The files in a list, which has a line for each. A line that starts with `#` says something else.
#[cfg_attr(not(target_os = "linux"), expect(dead_code, reason = "only a window of Linux is given one"))]
pub fn files(list: &str) -> Vec<PathBuf> {
    list.lines().map(str::trim).filter(|line| !line.starts_with('#')).filter_map(path).collect()
}
