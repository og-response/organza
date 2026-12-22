//! The way to the X server: the display that the environment names, and the cookie that lets the user in.

use std::env;
use std::fs;
use std::io::{self, Read, Write};
use std::net::TcpStream;
use std::os::fd::{AsRawFd, RawFd};
use std::os::linux::net::SocketAddrExt;
use std::os::unix::net::{SocketAddr, UnixStream};
use std::path::PathBuf;

use super::wire::Wire;

/// The connection to a server of this computer or of another.
pub enum Stream {
    Here(UnixStream),
    There(TcpStream),
}

impl Read for Stream {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        match self {
            Stream::Here(stream) => stream.read(bytes),
            Stream::There(stream) => stream.read(bytes),
        }
    }
}

impl Write for Stream {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        match self {
            Stream::Here(stream) => stream.write(bytes),
            Stream::There(stream) => stream.write(bytes),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl AsRawFd for Stream {
    fn as_raw_fd(&self) -> RawFd {
        match self {
            Stream::Here(stream) => stream.as_raw_fd(),
            Stream::There(stream) => stream.as_raw_fd(),
        }
    }
}

/// The computer and the number in the name of a display, such as `:0`, `:1.0` or `localhost:10.0`.
fn display(name: &str) -> Option<(&str, u16)> {
    let (host, number) = name.rsplit_once(':')?;
    let number = number.split_once('.').map_or(number, |parts| parts.0);
    Some((if host == "unix" { "" } else { host }, number.parse().ok()?))
}

/// The cookie for the display `number` of `host`, in a file of `xauth`: records of a kind of address, an address, a
/// number, the name of a way to let users in, and its data. This computer goes by its own name there.
fn cookie(file: &[u8], host: &[u8], number: u16) -> Option<Vec<u8>> {
    /// Kinds of addresses: any at all, which is a match for each.
    const ANY: [u8; 2] = [0xff, 0xff];
    let mut rest = file;
    let mut found: Option<(bool, &[u8])> = None;
    let number = number.to_string();
    while let Some((kind, after)) = rest.split_first_chunk::<2>() {
        let mut after = after;
        let mut field = || {
            let (length, tail) = after.split_first_chunk::<2>()?;
            let (field, tail) = tail.split_at_checked(usize::from(u16::from_be_bytes(*length)))?;
            after = tail;
            Some(field)
        };
        let (address, own, name, data) = (field()?, field()?, field()?, field()?);
        rest = after;
        if name != b"MIT-MAGIC-COOKIE-1" || !(own.is_empty() || own == number.as_bytes()) {
            continue;
        }
        let is_named = *kind == ANY || address == host;
        // One for another address is better than none: a computer may have changed its name.
        if found.is_none_or(|(was_named, _)| is_named && !was_named) {
            found = Some((is_named, data));
        }
    }
    found.map(|(_, data)| data.to_vec())
}

/// Greets the server of the display that the environment names.
pub fn connect() -> io::Result<Wire<Stream>> {
    let none = || io::Error::new(io::ErrorKind::NotFound, "neither WAYLAND_DISPLAY nor DISPLAY names a display");
    let name = env::var("DISPLAY").map_err(|_| none())?;
    let (host, number) = display(&name).ok_or_else(none)?;
    let stream = if host.is_empty() {
        let path = format!("/tmp/.X11-unix/X{number}");
        let hidden = || UnixStream::connect_addr(&SocketAddr::from_abstract_name(&path)?);
        Stream::Here(UnixStream::connect(&path).or_else(|err| hidden().map_err(|_| err))?)
    } else {
        let stream = TcpStream::connect((host, 6000 + number))?;
        stream.set_nodelay(true)?;
        Stream::There(stream)
    };
    let home = || Some(PathBuf::from(env::var_os("HOME")?).join(".Xauthority"));
    let file = env::var_os("XAUTHORITY").map(PathBuf::from).or_else(home).and_then(|path| fs::read(path).ok());
    let own = fs::read("/proc/sys/kernel/hostname").unwrap_or_default();
    let host = if matches!(host, "" | "localhost") { own.trim_ascii() } else { host.as_bytes() };
    let cookie = file.and_then(|file| cookie(&file, host, number));
    Wire::greet(stream, cookie.as_deref())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_display_has_a_computer_and_a_number() {
        assert_eq!(display(":0"), Some(("", 0)));
        assert_eq!(display("unix:1.0"), Some(("", 1)));
        assert_eq!(display("localhost:10.0"), Some(("localhost", 10)));
        assert_eq!((display("nonsense"), display(":x")), (None, None));
    }

    #[test]
    fn the_cookie_is_that_of_this_computer_and_display() {
        let record = |kind: u16, address: &str, number: &str, name: &str, data: &str| {
            let field = |field: &str| [&(field.len() as u16).to_be_bytes(), field.as_bytes()].concat();
            [kind.to_be_bytes().to_vec(), field(address), field(number), field(name), field(data)].concat()
        };
        let name = "MIT-MAGIC-COOKIE-1";
        let file = [
            record(256, "here", "1", name, "other display"),
            record(256, "there", "0", name, "other computer"),
            record(256, "here", "0", "XDM-AUTHORIZATION-1", "other way"),
            record(256, "here", "0", name, "right"),
            record(0xffff, "", "", name, "any"),
        ]
        .concat();
        let text = |cookie: Option<Vec<u8>>| cookie.map(|cookie| String::from_utf8(cookie).unwrap());
        assert_eq!(text(cookie(&file, b"here", 0)), Some("right".into()));
        assert_eq!(text(cookie(&file, b"new name", 0)), Some("any".into()));
        assert_eq!(text(cookie(&file[..60], b"new name", 0)), None);
        assert_eq!(cookie(&[], b"here", 0), None);
    }
}
