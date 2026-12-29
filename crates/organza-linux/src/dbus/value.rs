//! The values of D-Bus, and how they lie in a message.

use std::io;

/// The most bytes in an array.
const LONGEST_ARRAY: usize = 1 << 26;

/// The most containers inside one another.
const DEEPEST: usize = 64;

/// A value in a message. Each has a type, which the bus writes as a letter or, for a container, as a few.
#[derive(Clone, Debug, PartialEq)]
#[allow(missing_docs, reason = "the names are the types")]
pub enum Value {
    Byte(u8),
    Bool(bool),
    I16(i16),
    U16(u16),
    I32(i32),
    U32(u32),
    I64(i64),
    U64(u64),
    F64(f64),
    Text(String),
    /// The path of an object.
    Path(String),
    /// Types, as letters.
    Signature(String),
    /// The place of a file among those that came with the message.
    File(u32),
    /// Values of one type, which the letters say.
    Array(String, Vec<Value>),
    Struct(Vec<Value>),
    /// A key and its value, in an array.
    Entry(Box<(Value, Value)>),
    /// A value that brings its type.
    Variant(Box<Value>),
}

impl Value {
    /// The characters of a text or of a path.
    pub fn as_text(&self) -> Option<&str> {
        match self {
            Value::Text(text) | Value::Path(text) => Some(text),
            _ => None,
        }
    }

    /// An array of texts.
    pub fn texts<'a>(texts: impl IntoIterator<Item = &'a str>) -> Value {
        Value::Array("s".into(), texts.into_iter().map(|text| Value::Text(text.into())).collect())
    }

    /// Named values of any type: `a{sv}`, which most services take their options as.
    pub fn options<'a>(options: impl IntoIterator<Item = (&'a str, Value)>) -> Value {
        let entry = |(name, value): (&str, Value)| {
            Value::Entry(Box::new((Value::Text(name.into()), Value::Variant(Box::new(value)))))
        };
        Value::Array("{sv}".into(), options.into_iter().map(entry).collect())
    }

    /// The value that [`Value::options`] has under `name`.
    pub fn option(&self, name: &str) -> Option<&Value> {
        let Value::Array(_, entries) = self else { return None };
        entries.iter().find_map(|entry| match entry {
            Value::Entry(pair) if pair.0.as_text() == Some(name) => match &pair.1 {
                Value::Variant(value) => Some(&**value),
                value => Some(value),
            },
            _ => None,
        })
    }

    /// Adds the letters of the value's type.
    fn sign(&self, to: &mut String) {
        let last = match self {
            Value::Byte(_) => 'y',
            Value::Bool(_) => 'b',
            Value::I16(_) => 'n',
            Value::U16(_) => 'q',
            Value::I32(_) => 'i',
            Value::U32(_) => 'u',
            Value::I64(_) => 'x',
            Value::U64(_) => 't',
            Value::F64(_) => 'd',
            Value::Text(_) => 's',
            Value::Path(_) => 'o',
            Value::Signature(_) => 'g',
            Value::File(_) => 'h',
            Value::Variant(_) => 'v',
            Value::Array(element, _) => {
                to.push('a');
                return to.push_str(element);
            }
            Value::Struct(fields) => {
                to.push('(');
                fields.iter().for_each(|field| field.sign(to));
                ')'
            }
            Value::Entry(pair) => {
                to.push('{');
                pair.0.sign(to);
                pair.1.sign(to);
                '}'
            }
        };
        to.push(last);
    }
}

/// The types of `values`, as letters.
pub fn signature(values: &[Value]) -> String {
    let mut signature = String::new();
    values.iter().for_each(|value| value.sign(&mut signature));
    signature
}

fn invalid(why: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, format!("D-Bus: {why}"))
}

/// A value starts at a multiple of this from the start of the message.
fn alignment(first: u8) -> usize {
    match first {
        b'y' | b'g' | b'v' => 1,
        b'n' | b'q' => 2,
        b'x' | b't' | b'd' | b'(' | b'{' => 8,
        _ => 4,
    }
}

/// The part of a message that is written.
#[derive(Default)]
pub struct Writer {
    pub bytes: Vec<u8>,
}

impl Writer {
    /// Adds zeros up to a multiple of `to` bytes.
    pub fn pad(&mut self, to: usize) {
        self.bytes.resize(self.bytes.len().next_multiple_of(to), 0);
    }

    fn number<const N: usize>(&mut self, bytes: [u8; N]) {
        self.pad(N);
        self.bytes.extend(bytes);
    }

    pub fn u32(&mut self, number: u32) {
        self.number(number.to_le_bytes());
    }

    fn text(&mut self, text: &str) -> io::Result<()> {
        if text.contains('\0') {
            return Err(invalid("a text has a zero in it"));
        }
        self.bytes.extend(text.as_bytes());
        self.bytes.push(0);
        Ok(())
    }

    pub fn value(&mut self, value: &Value) -> io::Result<()> {
        match value {
            Value::Byte(byte) => self.bytes.push(*byte),
            Value::Bool(truth) => self.u32(u32::from(*truth)),
            Value::I16(number) => self.number(number.to_le_bytes()),
            Value::U16(number) => self.number(number.to_le_bytes()),
            Value::I32(number) => self.number(number.to_le_bytes()),
            Value::U32(number) | Value::File(number) => self.u32(*number),
            Value::I64(number) => self.number(number.to_le_bytes()),
            Value::U64(number) => self.number(number.to_le_bytes()),
            Value::F64(number) => self.number(number.to_le_bytes()),
            Value::Text(text) | Value::Path(text) => {
                self.u32(u32::try_from(text.len()).map_err(|_| invalid("a text is too long"))?);
                self.text(text)?;
            }
            Value::Signature(signature) => {
                self.bytes.push(u8::try_from(signature.len()).map_err(|_| invalid("a signature is too long"))?);
                self.text(signature)?;
            }
            Value::Array(element, values) => {
                self.u32(0);
                let length = self.bytes.len() - 4;
                self.pad(alignment(element.bytes().next().ok_or_else(|| invalid("an array of no type"))?));
                let start = self.bytes.len();
                for value in values {
                    let of = signature(std::slice::from_ref(value));
                    if of != *element {
                        return Err(invalid(&format!("{of} in an array of {element}")));
                    }
                    self.value(value)?;
                }
                let size = self.bytes.len() - start;
                if size > LONGEST_ARRAY {
                    return Err(invalid("an array is too long"));
                }
                self.bytes[length..length + 4].copy_from_slice(&(size as u32).to_le_bytes());
            }
            Value::Struct(fields) => {
                self.pad(8);
                fields.iter().try_for_each(|field| self.value(field))?;
            }
            Value::Entry(pair) => {
                self.pad(8);
                self.value(&pair.0)?;
                self.value(&pair.1)?;
            }
            Value::Variant(value) => {
                self.value(&Value::Signature(signature(std::slice::from_ref(value))))?;
                self.value(value)?;
            }
        }
        Ok(())
    }
}

/// The part of a message that is read. Another program wrote it, so nothing of it is taken for granted.
pub struct Reader<'a> {
    pub bytes: &'a [u8],
    pub at: usize,
    /// Whether the largest part of a number comes first.
    pub big: bool,
}

impl<'a> Reader<'a> {
    pub fn pad(&mut self, to: usize) -> io::Result<()> {
        self.at = self.at.next_multiple_of(to);
        if self.at > self.bytes.len() { Err(invalid("the message ends early")) } else { Ok(()) }
    }

    fn take(&mut self, count: usize) -> io::Result<&'a [u8]> {
        let rest = self.bytes.get(self.at..).unwrap_or_default();
        let taken = rest.get(..count).ok_or_else(|| invalid("the message ends early"))?;
        self.at += count;
        Ok(taken)
    }

    /// A number of `N` bytes, the smallest part first.
    fn number<const N: usize>(&mut self) -> io::Result<[u8; N]> {
        self.pad(N)?;
        let mut number = [0; N];
        number.copy_from_slice(self.take(N)?);
        if self.big {
            number.reverse();
        }
        Ok(number)
    }

    pub fn u32(&mut self) -> io::Result<u32> {
        self.number().map(u32::from_le_bytes)
    }

    fn text(&mut self, length: usize) -> io::Result<String> {
        let bytes = self.take(length)?;
        if self.take(1)? != [0] {
            return Err(invalid("a text does not end with a zero"));
        }
        String::from_utf8(bytes.to_vec()).map_err(|_| invalid("a text is not UTF-8"))
    }

    /// The values of the types that `signature` names.
    pub fn values(&mut self, signature: &str) -> io::Result<Vec<Value>> {
        self.values_in(signature.as_bytes(), 0)
    }

    fn values_in(&mut self, mut types: &[u8], depth: usize) -> io::Result<Vec<Value>> {
        let mut values = Vec::new();
        while !types.is_empty() {
            let (one, rest) = first_type(types, depth)?;
            values.push(self.value(one, depth)?);
            types = rest;
        }
        Ok(values)
    }

    /// The value of the one type that `of` is.
    fn value(&mut self, of: &[u8], depth: usize) -> io::Result<Value> {
        if depth > DEEPEST {
            return Err(invalid("a value is too deep"));
        }
        Ok(match of[0] {
            b'y' => Value::Byte(self.take(1)?[0]),
            b'b' => match self.u32()? {
                truth @ 0..=1 => Value::Bool(truth == 1),
                _ => return Err(invalid("a truth is neither 0 nor 1")),
            },
            b'n' => Value::I16(i16::from_le_bytes(self.number()?)),
            b'q' => Value::U16(u16::from_le_bytes(self.number()?)),
            b'i' => Value::I32(i32::from_le_bytes(self.number()?)),
            b'u' => Value::U32(self.u32()?),
            b'h' => Value::File(self.u32()?),
            b'x' => Value::I64(i64::from_le_bytes(self.number()?)),
            b't' => Value::U64(u64::from_le_bytes(self.number()?)),
            b'd' => Value::F64(f64::from_le_bytes(self.number()?)),
            b's' | b'o' => {
                let length = self.u32()? as usize;
                let text = self.text(length)?;
                if of[0] == b's' { Value::Text(text) } else { Value::Path(text) }
            }
            b'g' => Value::Signature(self.signature()?),
            b'v' => {
                let signature = self.signature()?;
                let (one, rest) = first_type(signature.as_bytes(), depth)?;
                if !rest.is_empty() {
                    return Err(invalid("a variant has more than one value"));
                }
                Value::Variant(Box::new(self.value(one, depth + 1)?))
            }
            b'a' => {
                let element = &of[1..];
                let length = self.u32()? as usize;
                self.pad(alignment(element[0]))?;
                let end = self.at + length;
                if length > LONGEST_ARRAY || end > self.bytes.len() {
                    return Err(invalid("an array is longer than its message"));
                }
                let mut values = Vec::new();
                while self.at < end {
                    values.push(self.value(element, depth + 1)?);
                }
                if self.at != end {
                    return Err(invalid("an array ends inside a value"));
                }
                Value::Array(String::from_utf8_lossy(element).into(), values)
            }
            b'(' => {
                self.pad(8)?;
                Value::Struct(self.values_in(&of[1..of.len() - 1], depth + 1)?)
            }
            _ => {
                self.pad(8)?;
                let pair = self.values_in(&of[1..of.len() - 1], depth + 1)?;
                let Ok([key, value]) = <[Value; 2]>::try_from(pair) else {
                    return Err(invalid("an entry is a key and a value"));
                };
                Value::Entry(Box::new((key, value)))
            }
        })
    }

    fn signature(&mut self) -> io::Result<String> {
        let length = self.take(1)?[0];
        self.text(usize::from(length))
    }
}

/// The first whole type of `types`, which are some, and the rest.
fn first_type(types: &[u8], depth: usize) -> io::Result<(&[u8], &[u8])> {
    let length = type_length(types, depth)?;
    Ok(types.split_at(length))
}

/// The number of letters of the first type.
fn type_length(types: &[u8], depth: usize) -> io::Result<usize> {
    if depth > DEEPEST {
        return Err(invalid("a type is too deep"));
    }
    let (first, rest) = types.split_first().ok_or_else(|| invalid("a type is missing"))?;
    let close = match first {
        b'y' | b'b' | b'n' | b'q' | b'i' | b'u' | b'x' | b't' | b'd' | b's' | b'o' | b'g' | b'h' | b'v' => {
            return Ok(1);
        }
        b'a' => return Ok(1 + type_length(rest, depth + 1)?),
        b'(' => b')',
        b'{' => b'}',
        _ => return Err(invalid("there is no such type")),
    };
    let mut at = 0;
    // A container of nothing would take no room, and an array of them would have no end.
    while at == 0 || rest.get(at) != Some(&close) {
        at += type_length(&rest[at..], depth + 1)?;
    }
    Ok(at + 2)
}
