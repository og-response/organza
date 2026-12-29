//! A client of D-Bus, the bus that the services of a Linux desktop are on: its
//! messages, and calls to other programs. It follows the D-Bus specification,
//! version 0.43, without the parts for files that are passed and for servers.

mod message;
#[cfg(test)]
pub(crate) mod testing;
mod value;

use std::collections::VecDeque;
use std::io::{self, Read, Write};

pub use message::{Kind, Message};
pub use value::Value;

/// The most bytes in a line of the greeting. The bus sends fewer than a hundred.
const LONGEST_LINE: usize = 4096;

/// A connection to the bus.
#[derive(Debug)]
pub struct Bus<S> {
    stream: S,
    serial: u32,
    name: String,
    /// What came while a call waited for its answer.
    early: VecDeque<Message>,
}

impl<S: Read + Write> Bus<S> {
    /// Greets the bus at the other end of `stream` as the user with the number `user`.
    pub fn greet(mut stream: S, user: u32) -> io::Result<Bus<S>> {
        // The name of the user is the hexadecimal form of the digits of the number.
        let digits: String = user.to_string().bytes().map(|digit| format!("{digit:02x}")).collect();
        stream.write_all(format!("\0AUTH EXTERNAL {digits}\r\n").as_bytes())?;
        let answer = line(&mut stream)?;
        if !answer.starts_with("OK ") {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, format!("the bus answers {answer:?}")));
        }
        stream.write_all(b"BEGIN\r\n")?;
        let mut bus = Bus { stream, serial: 0, name: String::new(), early: VecDeque::new() };
        let answer = bus.call_bus("Hello", Vec::new())?;
        let [Value::Text(name)] = answer.as_slice() else { return Err(unexpected("Hello", &answer)) };
        bus.name = name.clone();
        Ok(bus)
    }

    /// The name that the bus gave this connection, such as `:1.42`.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The other end.
    pub fn stream(&self) -> &S {
        &self.stream
    }

    /// Sends `message` and gives the number it went with.
    pub fn send(&mut self, message: Message) -> io::Result<u32> {
        // Zero is no number of a message.
        self.serial = self.serial.checked_add(1).unwrap_or(1);
        let message = Message { serial: self.serial, ..message };
        self.stream.write_all(&message.to_bytes()?)?;
        Ok(message.serial)
    }

    /// Calls a method and waits for its answer. An error when the other program answers one.
    pub fn call(&mut self, call: Message) -> io::Result<Vec<Value>> {
        let name = call.member.clone();
        let serial = self.send(call)?;
        loop {
            let message = Message::read(&mut self.stream)?;
            if message.reply_to != Some(serial) {
                self.early.push_back(message);
                continue;
            }
            return match message.kind {
                Kind::Error => {
                    let why = message.body.first().and_then(Value::as_text).unwrap_or_default();
                    Err(io::Error::other(format!("{name}: {} {why}", message.error.trim_end())))
                }
                _ => Ok(message.body),
            };
        }
    }

    /// Calls a method of the bus itself.
    pub fn call_bus(&mut self, member: &str, body: Vec<Value>) -> io::Result<Vec<Value>> {
        let bus = "org.freedesktop.DBus";
        self.call(Message::call(bus, "/org/freedesktop/DBus", bus, member, body))
    }

    /// Asks the bus for the signals that `rule` describes.
    pub fn listen(&mut self, rule: &str) -> io::Result<()> {
        self.call_bus("AddMatch", vec![Value::Text(rule.into())]).map(drop)
    }

    /// Whether a message came while a call waited for its answer.
    pub fn has_early(&self) -> bool {
        !self.early.is_empty()
    }

    /// The next message that is no answer to a call of this connection. It waits for one.
    pub fn receive(&mut self) -> io::Result<Message> {
        match self.early.pop_front() {
            Some(message) => Ok(message),
            None => Message::read(&mut self.stream),
        }
    }
}

/// The error for an answer of a wrong form.
pub fn unexpected(what: &str, answer: &[Value]) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("{what} answers {answer:?}"))
}

/// A line of the greeting, without its end.
fn line(stream: &mut impl Read) -> io::Result<String> {
    let mut line = Vec::new();
    // One byte at a time, as what follows the last line is no line.
    let mut byte = [0];
    while !line.ends_with(b"\r\n") {
        if line.len() == LONGEST_LINE {
            return Err(io::Error::new(io::ErrorKind::InvalidData, "the bus greets without an end"));
        }
        stream.read_exact(&mut byte)?;
        line.push(byte[0]);
    }
    line.truncate(line.len() - 2);
    String::from_utf8(line).map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))
}

/// Where the session's bus listens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Address {
    /// A socket in the file system.
    Path(Vec<u8>),
    /// A socket with a name of its own, outside the file system.
    Abstract(Vec<u8>),
}

/// The addresses in `list` that a client can use: `unix:path=/run/user/1000/bus;…`.
pub fn addresses(list: &str) -> Vec<Address> {
    let one = |address: &str| {
        let pairs = address.strip_prefix("unix:")?.split(',').filter_map(|pair| pair.split_once('='));
        pairs.into_iter().find_map(|(key, value)| match key {
            "path" => Some(Address::Path(percent_decoded(value))),
            "abstract" => Some(Address::Abstract(percent_decoded(value))),
            _ => None,
        })
    };
    list.split(';').filter_map(one).collect()
}

/// `text` with each `%20` as the byte it stands for.
pub fn percent_decoded(text: &str) -> Vec<u8> {
    let mut rest = text.as_bytes();
    let mut decoded = Vec::with_capacity(rest.len());
    while let [first, after @ ..] = rest {
        let digit = |at: usize| after.get(at).and_then(|digit| char::from(*digit).to_digit(16));
        if let (b'%', Some(high), Some(low)) = (first, digit(0), digit(1)) {
            decoded.push((high * 16 + low) as u8);
            rest = &after[2..];
        } else {
            decoded.push(*first);
            rest = after;
        }
    }
    decoded
}

/// The bus of the user's session.
#[cfg(target_os = "linux")]
pub fn session() -> io::Result<Bus<std::os::unix::net::UnixStream>> {
    use std::os::unix::ffi::OsStringExt;

    let mut list = std::env::var("DBUS_SESSION_BUS_ADDRESS").map(|list| addresses(&list)).unwrap_or_default();
    if let Some(folder) = std::env::var_os("XDG_RUNTIME_DIR") {
        let mut path = folder.into_vec();
        path.extend(b"/bus");
        list.push(Address::Path(path));
    }
    let mut last = io::Error::new(io::ErrorKind::NotFound, "there is no session bus");
    for address in list {
        match connect(&address) {
            Ok(bus) => return Ok(bus),
            Err(err) => last = err,
        }
    }
    Err(last)
}

/// The bus that listens at `address`.
#[cfg(target_os = "linux")]
pub fn connect(address: &Address) -> io::Result<Bus<std::os::unix::net::UnixStream>> {
    use std::ffi::OsStr;
    use std::os::linux::net::SocketAddrExt;
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::MetadataExt;
    use std::os::unix::net::{SocketAddr, UnixStream};

    let stream = match address {
        Address::Path(path) => UnixStream::connect(OsStr::from_bytes(path)),
        Address::Abstract(name) => UnixStream::connect_addr(&SocketAddr::from_abstract_name(name)?),
    };
    Bus::greet(stream?, std::fs::metadata("/proc/self")?.uid())
}

#[cfg(test)]
mod tests;
