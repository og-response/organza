//! The other end of a bus, for the tests of those that use one.

use std::io::{self, PipeReader, PipeWriter, Read, Write, pipe};

use super::{Kind, Message, Value};

/// The two directions of a socket.
pub struct Duplex(PipeReader, PipeWriter);

impl Read for Duplex {
    fn read(&mut self, bytes: &mut [u8]) -> io::Result<usize> {
        self.0.read(bytes)
    }
}

impl Write for Duplex {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.1.write(bytes)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.1.flush()
    }
}

impl Duplex {
    /// Both ends of a connection.
    pub fn pair() -> (Duplex, Duplex) {
        let ((read_here, write_there), (read_there, write_here)) = (pipe().unwrap(), pipe().unwrap());
        (Duplex(read_here, write_here), Duplex(read_there, write_there))
    }

    /// Plays the bus while the user 1000 greets it.
    pub fn answer_greeting(&mut self) {
        let mut greeting = [0; 24 + 1];
        self.read_exact(&mut greeting).unwrap();
        assert_eq!(&greeting, b"\0AUTH EXTERNAL 31303030\r\n", "the user 1000");
        self.write_all(b"OK 1234deadbeef\r\n").unwrap();
        let mut begin = [0; 7];
        self.read_exact(&mut begin).unwrap();
        assert_eq!(&begin, b"BEGIN\r\n");
        let hello = Message::read(self).unwrap();
        assert_eq!(hello.member, "Hello");
        self.answer(&hello, vec![text(":1.7")]);
    }

    pub fn answer(&mut self, call: &Message, body: Vec<Value>) {
        self.say(&Message { serial: 1, reply_to: Some(call.serial), body, ..Message::new(Kind::Answer) });
    }

    pub fn say(&mut self, message: &Message) {
        self.write_all(&message.to_bytes().unwrap()).unwrap();
    }
}

pub fn text(text: &str) -> Value {
    Value::Text(text.into())
}

pub fn signal(path: &str, interface: &str, member: &str, body: Vec<Value>) -> Message {
    Message { kind: Kind::Signal, serial: 9, ..Message::call("", path, interface, member, body) }
}
