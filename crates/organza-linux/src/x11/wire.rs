//! The protocol of the X Window System, version 11: requests, their answers, and events. It follows the document of
//! X.Org. Numbers are in the order of this computer, which the greeting says.

use std::collections::VecDeque;
use std::io::{self, Read, Write};

/// A number of what a server sent. Zero past its end, as the older versions of an extension send less.
pub fn u8_at(bytes: &[u8], at: usize) -> u8 {
    bytes.get(at).copied().unwrap_or(0)
}

pub fn u16_at(bytes: &[u8], at: usize) -> u16 {
    bytes.get(at..).and_then(|rest| rest.first_chunk()).map_or(0, |&number| u16::from_ne_bytes(number))
}

pub fn i16_at(bytes: &[u8], at: usize) -> i16 {
    u16_at(bytes, at) as i16
}

pub fn u32_at(bytes: &[u8], at: usize) -> u32 {
    bytes.get(at..).and_then(|rest| rest.first_chunk()).map_or(0, |&number| u32::from_ne_bytes(number))
}

/// The numbers of 32 bits in `bytes`.
pub fn u32s(bytes: &[u8]) -> impl Iterator<Item = u32> {
    bytes.as_chunks().0.iter().map(|&number| u32::from_ne_bytes(number))
}

/// A request, which is written from its start to its end.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request(Vec<u8>);

impl Request {
    /// The request `major`, with `second` as its next byte: the number of a request of an extension, or a detail.
    pub fn new(major: u8, second: u8) -> Request {
        Request(vec![major, second, 0, 0])
    }

    pub fn u8(mut self, number: u8) -> Request {
        self.0.push(number);
        self
    }

    pub fn u16(mut self, number: u16) -> Request {
        self.0.extend(number.to_ne_bytes());
        self
    }

    pub fn i16(self, number: i16) -> Request {
        self.u16(number as u16)
    }

    pub fn u32(mut self, number: u32) -> Request {
        self.0.extend(number.to_ne_bytes());
        self
    }

    pub fn u32s(self, numbers: &[u32]) -> Request {
        numbers.iter().fold(self, |request, &number| request.u32(number))
    }

    /// Bytes, and zeros up to the next number.
    pub fn bytes(mut self, bytes: &[u8]) -> Request {
        self.0.extend_from_slice(bytes);
        self.0.resize(self.0.len().next_multiple_of(4), 0);
        self
    }

    /// The bytes as they are sent. A long one says its length elsewhere, which a server has to allow first.
    fn finish(mut self) -> Vec<u8> {
        self.0.resize(self.0.len().next_multiple_of(4), 0);
        match u16::try_from(self.0.len() / 4) {
            Ok(length) => self.0[2..4].copy_from_slice(&length.to_ne_bytes()),
            Err(_) => {
                let length = (self.0.len() / 4 + 1) as u32;
                self.0.splice(4..4, length.to_ne_bytes());
            }
        }
        self.0
    }
}

/// What a server says when it is greeted.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Setup {
    /// The numbers that this client names its objects with: those with bits of the mask alone, after the first.
    first_id: u32,
    id_mask: u32,
    pub root: u32,
    /// The size of the first screen in pixels.
    pub size: (u16, u16),
    /// The most bytes of a request.
    pub longest: usize,
}

impl Setup {
    fn read(bytes: &[u8]) -> Setup {
        let (vendor, formats) = (usize::from(u16_at(bytes, 24)), usize::from(u8_at(bytes, 29)));
        let screen = 40 + vendor.next_multiple_of(4) + formats * 8;
        Setup {
            first_id: u32_at(bytes, 12),
            id_mask: u32_at(bytes, 16),
            root: u32_at(bytes, screen),
            size: (u16_at(bytes, screen + 20), u16_at(bytes, screen + 22)),
            longest: usize::from(u16_at(bytes, 26)) * 4,
        }
    }
}

/// An extension that the server has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Extension {
    /// The first byte of its requests.
    pub major: u8,
    /// The number that its events start from.
    pub events: u8,
}

/// The connection to a server, over anything that carries bytes.
pub struct Wire<S> {
    stream: S,
    pub setup: Setup,
    /// How many requests were sent, and the objects that were named.
    sent: u64,
    named: u32,
    /// What is still to be sent, and what came and was not read yet.
    out: Vec<u8>,
    come: Vec<u8>,
    events: VecDeque<Vec<u8>>,
}

/// A request that has an answer.
#[must_use]
pub struct Asked(u64);

/// What came from the server.
enum Came {
    Answer(u16, Vec<u8>),
    Refusal(u16),
    Event(Vec<u8>),
}

fn ended() -> io::Error {
    io::Error::new(io::ErrorKind::ConnectionAborted, "the X server ended the connection")
}

impl<S: Read + Write> Wire<S> {
    /// Greets the server at the other end of `stream`, with the `cookie` that lets this user in.
    pub fn greet(mut stream: S, cookie: Option<&[u8]>) -> io::Result<Wire<S>> {
        let order = if cfg!(target_endian = "little") { b'l' } else { b'B' };
        let (name, data): (&[u8], _) = cookie.map_or((b"", &[][..]), |cookie| (b"MIT-MAGIC-COOKIE-1", cookie));
        let greeting = Request::new(order, 0);
        let mut greeting = greeting.0;
        greeting.truncate(2);
        let greeting = Request(greeting).u16(11).u16(0).u16(name.len() as u16).u16(data.len() as u16).u16(0);
        stream.write_all(&greeting.bytes(name).bytes(data).0)?;
        let mut head = [0; 8];
        stream.read_exact(&mut head)?;
        let mut bytes = head.to_vec();
        bytes.resize(8 + usize::from(u16_at(&head, 6)) * 4, 0);
        stream.read_exact(&mut bytes[8..])?;
        if head[0] != 1 {
            let why = String::from_utf8_lossy(&bytes[8..]).trim_end_matches(['\0', '\n']).to_owned();
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, format!("the X server refuses: {why}")));
        }
        let setup = Setup::read(&bytes);
        let mut wire =
            Wire { stream, setup, sent: 0, named: 0, out: Vec::new(), come: Vec::new(), events: VecDeque::new() };
        // Requests may be longer from here on.
        if let Some(long) = wire.extension("BIG-REQUESTS")?
            && let Some(answer) = wire.ask(Request::new(long.major, 0))?
        {
            wire.setup.longest = u32_at(&answer, 8) as usize * 4;
        }
        Ok(wire)
    }

    /// A number for a new object.
    pub fn new_id(&mut self) -> u32 {
        // The mask is a run of bits.
        let step = self.setup.id_mask & self.setup.id_mask.wrapping_neg();
        let id = self.setup.first_id | (self.named.wrapping_mul(step) & self.setup.id_mask);
        self.named += 1;
        id
    }

    /// Sends a request with the next [`Wire::flush`].
    pub fn send(&mut self, request: Request) {
        self.sent += 1;
        self.out.extend(request.finish());
    }

    /// Sends a request that has an answer, for [`Wire::answer`].
    pub fn start(&mut self, request: Request) -> Asked {
        self.send(request);
        Asked(self.sent)
    }

    /// Waits for the answer to a request. `None` when the server refuses it.
    pub fn answer(&mut self, asked: &Asked) -> io::Result<Option<Vec<u8>>> {
        self.flush()?;
        loop {
            while let Some(came) = self.take() {
                match came {
                    // The answers come in the order of the requests.
                    Came::Answer(number, answer) if number == asked.0 as u16 => return Ok(Some(answer)),
                    Came::Refusal(number) if number == asked.0 as u16 => return Ok(None),
                    Came::Event(event) => self.events.push_back(event),
                    Came::Answer(..) | Came::Refusal(..) => {}
                }
            }
            self.read()?;
        }
    }

    pub fn ask(&mut self, request: Request) -> io::Result<Option<Vec<u8>>> {
        let asked = self.start(request);
        self.answer(&asked)
    }

    /// The next event. It does not wait for one.
    pub fn next(&mut self) -> Option<Vec<u8>> {
        while self.events.is_empty() {
            if let Came::Event(event) = self.take()? {
                self.events.push_back(event);
            }
        }
        self.events.pop_front()
    }

    /// Whether an event came that nobody took yet.
    pub fn has_next(&mut self) -> bool {
        let next = self.next();
        let has = next.is_some();
        self.put_back(next.into_iter().collect());
        has
    }

    /// Puts events back that came before those that wait.
    pub fn put_back(&mut self, events: Vec<Vec<u8>>) {
        for event in events.into_iter().rev() {
            self.events.push_front(event);
        }
    }

    pub fn flush(&mut self) -> io::Result<()> {
        self.stream.write_all(&self.out)?;
        self.out.clear();
        self.stream.flush()
    }

    /// Takes in what the server sent, or waits for something.
    pub fn read(&mut self) -> io::Result<()> {
        let mut some = [0; 4096];
        match self.stream.read(&mut some)? {
            0 => Err(ended()),
            length => {
                self.come.extend_from_slice(&some[..length]);
                Ok(())
            }
        }
    }

    /// The next whole message of what came.
    fn take(&mut self) -> Option<Came> {
        const REFUSAL: u8 = 0;
        const ANSWER: u8 = 1;
        const LONG_EVENT: u8 = 35;
        let first = *self.come.first()?;
        let kind = first & 0x7f;
        let is_long = first == ANSWER || kind == LONG_EVENT;
        let length = if is_long && self.come.len() >= 8 { 32 + u32_at(&self.come, 4) as usize * 4 } else { 32 };
        if self.come.len() < length {
            return None;
        }
        let message: Vec<u8> = self.come.drain(..length).collect();
        let number = u16_at(&message, 2);
        Some(match first {
            REFUSAL => Came::Refusal(number),
            ANSWER => Came::Answer(number, message),
            _ => Came::Event(message),
        })
    }

    /// The extension `name`, if the server has it.
    pub fn extension(&mut self, name: &str) -> io::Result<Option<Extension>> {
        const QUERY_EXTENSION: u8 = 98;
        let ask = Request::new(QUERY_EXTENSION, 0).u16(name.len() as u16).u16(0).bytes(name.as_bytes());
        let answer = self.ask(ask)?.filter(|answer| u8_at(answer, 8) != 0);
        Ok(answer.map(|answer| Extension { major: answer[9], events: answer[10] }))
    }

    /// The numbers that the server has for `names`.
    pub fn atoms<const N: usize>(&mut self, names: [&str; N]) -> io::Result<[u32; N]> {
        const INTERN_ATOM: u8 = 16;
        let asked = names
            .map(|name| self.start(Request::new(INTERN_ATOM, 0).u16(name.len() as u16).u16(0).bytes(name.as_bytes())));
        let mut atoms = [0; N];
        for (atom, asked) in atoms.iter_mut().zip(&asked) {
            *atom = self.answer(asked)?.map_or(0, |answer| u32_at(&answer, 8));
        }
        Ok(atoms)
    }

    pub fn stream(&self) -> &S {
        &self.stream
    }
}
