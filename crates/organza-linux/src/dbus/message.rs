//! The messages of D-Bus.

use std::io::{self, Read};

use super::value::{Reader, Value, Writer, signature};

/// The most bytes of a message.
const LONGEST: usize = 1 << 27;

/// The version of the protocol.
const VERSION: u8 = 1;

/// What a message is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Kind {
    /// Calls a method.
    Call = 1,
    /// Answers a call.
    Answer = 2,
    /// Answers a call that failed.
    Error = 3,
    /// Tells everyone who listens.
    Signal = 4,
    /// A kind that is not known here, and means nothing.
    Unknown = 0,
}

/// A message. A name that it has not is empty.
#[derive(Clone, Debug, PartialEq)]
pub struct Message {
    /// What it is.
    pub kind: Kind,
    /// How it is to be taken: [`Message::NO_ANSWER`] and [`Message::NO_START`].
    pub flags: u8,
    /// Its number among those of the sender. [`super::Bus::send`] gives it.
    pub serial: u32,
    /// The number of the call that it answers.
    pub reply_to: Option<u32>,
    /// The object that is called or that tells.
    pub path: String,
    /// The group of the method or the signal.
    pub interface: String,
    /// The name of the method or the signal.
    pub member: String,
    /// The name of the error.
    pub error: String,
    /// Who gets it.
    pub destination: String,
    /// Who sent it. The bus fills it in.
    pub sender: String,
    /// The arguments.
    pub body: Vec<Value>,
}

impl Message {
    /// The flag of a call whose sender waits for no answer.
    pub const NO_ANSWER: u8 = 1;
    /// The flag of a call that starts no program that is not running.
    pub const NO_START: u8 = 2;

    /// A message of `kind` with nothing in it.
    pub fn new(kind: Kind) -> Message {
        Message {
            kind,
            flags: 0,
            serial: 0,
            reply_to: None,
            path: String::new(),
            interface: String::new(),
            member: String::new(),
            error: String::new(),
            destination: String::new(),
            sender: String::new(),
            body: Vec::new(),
        }
    }

    /// Calls the method `member` of `interface` of the object at `path` of the program `destination`.
    pub fn call(destination: &str, path: &str, interface: &str, member: &str, body: Vec<Value>) -> Message {
        Message {
            destination: destination.into(),
            path: path.into(),
            interface: interface.into(),
            member: member.into(),
            body,
            ..Message::new(Kind::Call)
        }
    }

    /// Tells everyone who listens the signal `member` of `interface` of the object at `path`.
    pub fn signal(path: &str, interface: &str, member: &str, body: Vec<Value>) -> Message {
        Message { kind: Kind::Signal, ..Message::call("", path, interface, member, body) }
    }

    /// Answers this call with `body`.
    pub fn answer(&self, body: Vec<Value>) -> Message {
        let (reply_to, destination) = (Some(self.serial), self.sender.clone());
        Message { reply_to, destination, body, ..Message::new(Kind::Answer) }
    }

    /// Answers this call, which fails with the error `name` and says why.
    pub fn refusal(&self, name: &str, why: &str) -> Message {
        let error = name.into();
        Message { kind: Kind::Error, error, ..self.answer(vec![Value::Text(why.into())]) }
    }

    /// Whether it is the signal `member` of `interface`.
    pub fn is_signal(&self, interface: &str, member: &str) -> bool {
        self.kind == Kind::Signal && self.interface == interface && self.member == member
    }

    /// The message as it goes over the bus.
    pub fn to_bytes(&self) -> io::Result<Vec<u8>> {
        let mut body = Writer::default();
        self.body.iter().try_for_each(|value| body.value(value))?;
        let text = |text: &String| (!text.is_empty()).then(|| Value::Text(text.clone()));
        let fields = [
            (1, (!self.path.is_empty()).then(|| Value::Path(self.path.clone()))),
            (2, text(&self.interface)),
            (3, text(&self.member)),
            (4, text(&self.error)),
            (5, self.reply_to.map(Value::U32)),
            (6, text(&self.destination)),
            (7, text(&self.sender)),
            (8, (!self.body.is_empty()).then(|| Value::Signature(signature(&self.body)))),
        ];
        let field = |(code, value): (u8, Option<Value>)| {
            Some(Value::Struct(vec![Value::Byte(code), Value::Variant(Box::new(value?))]))
        };
        let mut message = Writer { bytes: vec![b'l', self.kind as u8, self.flags, VERSION] };
        message.u32(u32::try_from(body.bytes.len()).unwrap_or(u32::MAX));
        message.u32(self.serial);
        message.value(&Value::Array("(yv)".into(), fields.into_iter().filter_map(field).collect()))?;
        message.pad(8);
        message.bytes.append(&mut body.bytes);
        if message.bytes.len() > LONGEST {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "a message of D-Bus is too long"));
        }
        Ok(message.bytes)
    }

    /// The next message of `stream`. It waits for one.
    pub fn read(stream: &mut impl Read) -> io::Result<Message> {
        let invalid = |why: &str| io::Error::new(io::ErrorKind::InvalidData, format!("D-Bus: {why}"));
        let mut bytes = vec![0; 16];
        stream.read_exact(&mut bytes)?;
        let big = match bytes[0] {
            b'l' => false,
            b'B' => true,
            _ => return Err(invalid("a message starts with no order of bytes")),
        };
        if bytes[3] != VERSION {
            return Err(invalid("a message of another version"));
        }
        let mut start = Reader { bytes: &bytes, at: 4, big };
        let (body, serial, fields) = (start.u32()? as usize, start.u32()?, start.u32()? as usize);
        let head = 16usize.saturating_add(fields).next_multiple_of(8);
        let whole = head.saturating_add(body);
        if whole > LONGEST {
            return Err(invalid("a message is too long"));
        }
        stream.take((whole - 16) as u64).read_to_end(&mut bytes)?;
        if bytes.len() < whole {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        let kind = [Kind::Call, Kind::Answer, Kind::Error, Kind::Signal].into_iter().find(|k| *k as u8 == bytes[1]);
        let mut message = Message { serial, flags: bytes[2], ..Message::new(kind.unwrap_or(Kind::Unknown)) };
        let mut types = String::new();
        let mut reader = Reader { bytes: &bytes, at: 12, big };
        let fields = reader.values("a(yv)")?;
        let [Value::Array(_, fields)] = fields.as_slice() else { return Err(invalid("a message has no fields")) };
        for field in fields {
            let Value::Struct(field) = field else { continue };
            let [Value::Byte(code), Value::Variant(value)] = field.as_slice() else { continue };
            match (code, &**value) {
                (1, Value::Path(path)) => message.path = path.clone(),
                (2, Value::Text(name)) => message.interface = name.clone(),
                (3, Value::Text(name)) => message.member = name.clone(),
                (4, Value::Text(name)) => message.error = name.clone(),
                (5, Value::U32(serial)) => message.reply_to = Some(*serial),
                (6, Value::Text(name)) => message.destination = name.clone(),
                (7, Value::Text(name)) => message.sender = name.clone(),
                (8, Value::Signature(signature)) => types = signature.clone(),
                (1..=8, _) => return Err(invalid("a field of a message has a wrong type")),
                // One that is not known here means nothing.
                _ => {}
            }
        }
        reader.pad(8)?;
        message.body = reader.values(&types)?;
        Ok(message)
    }
}
