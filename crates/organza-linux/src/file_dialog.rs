//! The dialogs of the desktop that choose files. A portal shows them: the
//! service that every desktop has for its programs, in a sandbox or not.

use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use organza::{FileDialog, FileDialogKind, FileFilter};

use crate::dbus::{Bus, Message, Value, percent_decoded, unexpected};

const PORTAL: &str = "org.freedesktop.portal.Desktop";
const OBJECT: &str = "/org/freedesktop/portal/desktop";
const CHOOSER: &str = "org.freedesktop.portal.FileChooser";
const REQUEST: &str = "org.freedesktop.portal.Request";

/// Shows `dialog` over the window `parent`, on this thread until it closes, and
/// gives what the user chose: nothing when it was cancelled. `parent` is the window as portals
/// name it, such as `x11:2a00007`, or empty.
#[cfg(target_os = "linux")]
pub fn show_file_dialog(parent: &str, dialog: &FileDialog) -> io::Result<Vec<PathBuf>> {
    choose_files(&mut crate::dbus::session()?, parent, dialog)
}

/// Shows `dialog` through the portal on this `bus`, as `show_file_dialog` does on the session's own bus.
pub fn choose_files<S: Read + Write>(bus: &mut Bus<S>, parent: &str, dialog: &FileDialog) -> io::Result<Vec<PathBuf>> {
    // Both come before the call, so no answer is missed.
    bus.listen(&format!("type='signal',sender='{PORTAL}',interface='{REQUEST}',member='Response'"))?;
    bus.listen(&format!(
        "type='signal',sender='org.freedesktop.DBus',interface='org.freedesktop.DBus',\
         member='NameOwnerChanged',arg0='{PORTAL}'"
    ))?;
    let member = if dialog.kind == FileDialogKind::Save { "SaveFile" } else { "OpenFile" };
    let title = dialog.title.clone().unwrap_or_default();
    let body = vec![Value::Text(parent.into()), Value::Text(title), options(dialog)];
    let answer = bus.call(Message::call(PORTAL, OBJECT, CHOOSER, member, body))?;
    let [Value::Path(request)] = answer.as_slice() else { return Err(unexpected(member, &answer)) };
    loop {
        let message = bus.receive()?;
        if message.is_signal(REQUEST, "Response") && message.path == *request {
            return chosen(&message.body);
        }
        // The portal starts at the call when it was not there: only its end is the end of the dialog.
        let owners = message.body.as_slice();
        if message.is_signal("org.freedesktop.DBus", "NameOwnerChanged")
            && matches!(owners, [Value::Text(name), Value::Text(_), Value::Text(new)] if name == PORTAL && new.is_empty())
        {
            return Err(io::Error::new(io::ErrorKind::ConnectionAborted, "the portal ended while its dialog was open"));
        }
    }
}

/// The files in the portal's response.
fn chosen(response: &[Value]) -> io::Result<Vec<PathBuf>> {
    let [Value::U32(code), results] = response else { return Err(unexpected("Response", response)) };
    if *code != 0 {
        return Ok(Vec::new());
    }
    let Some(Value::Array(_, uris)) = results.option("uris") else { return Err(unexpected("Response", response)) };
    Ok(uris.iter().filter_map(Value::as_text).filter_map(path).collect())
}

/// The path of a file from its address, such as `file:///home/me/a%20b.txt`.
fn path(uri: &str) -> Option<PathBuf> {
    let place = uri.strip_prefix("file://")?;
    // A host may stand before the path. Only this computer has files.
    let bytes = percent_decoded(&place[place.find('/')?..]);
    #[cfg(unix)]
    return Some(std::os::unix::ffi::OsStringExt::from_vec(bytes)).map(|path: std::ffi::OsString| path.into());
    #[cfg(not(unix))]
    String::from_utf8(bytes).ok().map(PathBuf::from)
}

/// What the portal is told about `dialog`.
fn options(dialog: &FileDialog) -> Value {
    let mut options = vec![("modal", Value::Bool(true))];
    match dialog.kind {
        FileDialogKind::Open | FileDialogKind::Save => {}
        FileDialogKind::OpenMany => options.push(("multiple", Value::Bool(true))),
        FileDialogKind::Folder => options.push(("directory", Value::Bool(true))),
    }
    if !dialog.name.is_empty() {
        options.push(("current_name", Value::Text(dialog.name.clone())));
    }
    if let Some(folder) = dialog.folder.as_deref().and_then(|folder| std::path::absolute(folder).ok())
        && folder.is_dir()
    {
        options.push(("current_folder", bytes(&folder)));
    }
    if dialog.kind != FileDialogKind::Folder && !dialog.filters.is_empty() {
        options.push(("filters", Value::Array("(sa(us))".into(), dialog.filters.iter().map(filter).collect())));
    }
    Value::options(options)
}

/// A path as the portal takes it: its bytes and a zero.
fn bytes(path: &Path) -> Value {
    let bytes = path.as_os_str().as_encoded_bytes().iter().chain(&[0]);
    Value::Array("y".into(), bytes.map(|byte| Value::Byte(*byte)).collect())
}

/// A type of files: its name, and a pattern for each extension.
fn filter(filter: &FileFilter) -> Value {
    let pattern = |extension: &String| Value::Struct(vec![Value::U32(0), Value::Text(pattern(extension))]);
    let patterns = Value::Array("(us)".into(), filter.extensions.iter().map(pattern).collect());
    Value::Struct(vec![Value::Text(filter.name.clone()), patterns])
}

/// The pattern of an extension in any case, as `.JPG` is a picture too: `*.[jJ][pP][gG]`.
fn pattern(extension: &str) -> String {
    let letter = |letter: char| match letter {
        'a'..='z' | 'A'..='Z' => format!("[{}{}]", letter.to_ascii_lowercase(), letter.to_ascii_uppercase()),
        '*' | '?' | '[' | ']' => format!("[{letter}]"),
        letter => letter.into(),
    };
    extension.chars().fold(String::from("*."), |pattern, next| pattern + &letter(next))
}

#[cfg(test)]
mod tests;
