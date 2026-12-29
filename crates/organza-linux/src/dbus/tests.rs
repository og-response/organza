use std::io::Cursor;

use super::value::{Reader, Writer, signature};
use super::*;

fn text(text: &str) -> Value {
    Value::Text(text.into())
}

/// One value of every type, some of them in one another.
fn everything() -> Vec<Value> {
    vec![
        Value::Byte(7),
        Value::Bool(true),
        Value::I16(-2),
        Value::Byte(1),
        Value::U16(65535),
        Value::I32(i32::MIN),
        Value::Byte(1),
        Value::U32(u32::MAX),
        Value::I64(i64::MIN),
        Value::Byte(1),
        Value::U64(u64::MAX),
        Value::F64(-0.5),
        text(""),
        text("naïve 日本 🦀"),
        Value::Path("/a/b_1".into()),
        Value::Signature("a{sv}".into()),
        Value::File(3),
        Value::texts([]),
        Value::texts(["a", "bcd"]),
        Value::Byte(1),
        Value::Array("t".into(), vec![]),
        Value::Array("(yt)".into(), vec![Value::Struct(vec![Value::Byte(9), Value::U64(1)]); 2]),
        Value::options([("one", Value::U32(1)), ("many", Value::options([("deep", Value::texts(["x"]))]))]),
        Value::Variant(Box::new(Value::Struct(vec![text("in"), Value::Bool(false)]))),
    ]
}

#[test]
fn every_value_comes_back_as_it_was_written() {
    let call = Message::call("to.me", "/a", "in.ter", "Face", everything());
    let message = Message { serial: 5, flags: Message::NO_ANSWER | Message::NO_START, ..call };
    let bytes = message.to_bytes().unwrap();
    let mut stream = Cursor::new([bytes.clone(), bytes].concat());
    assert_eq!(Message::read(&mut stream).unwrap(), message);
    assert_eq!(Message::read(&mut stream).unwrap(), message, "the first took its own bytes and no more");
    assert_eq!(Message::read(&mut stream).unwrap_err().kind(), io::ErrorKind::UnexpectedEof);
    assert_eq!(signature(&message.body), "ybnyqiyuxytdssoghasasyata(yt)a{sv}v");
}

/// The bytes are worked out by hand from the specification.
#[test]
fn a_message_lies_in_its_bytes_as_the_specification_says() {
    let message = Message { serial: 2, ..Message::call("", "/o", "", "M", vec![Value::Byte(9), Value::U32(258)]) };
    let expected: &[u8] = &[
        b'l', 1, 0, 1, 8, 0, 0, 0, 2, 0, 0, 0, 40, 0, 0,
        0, // order, call, no flags, version; body, serial, fields
        1, 1, b'o', 0, 2, 0, 0, 0, b'/', b'o', 0, 0, 0, 0, 0, 0, // the path, up to a multiple of eight
        3, 1, b's', 0, 1, 0, 0, 0, b'M', 0, 0, 0, 0, 0, 0, 0, // the member
        8, 1, b'g', 0, 2, b'y', b'u', 0, // the signature
        9, 0, 0, 0, 2, 1, 0, 0, // the body
    ];
    assert_eq!(message.to_bytes().unwrap(), expected);
}

#[test]
fn a_message_with_the_largest_part_first_is_read() {
    let bytes: &[u8] = &[
        b'B', 2, 0, 1, 0, 0, 0, 8, 0, 0, 0, 7, 0, 0, 0, 15, // order, answer; body, serial, fields
        5, 1, b'u', 0, 0, 0, 1, 2, // it answers 258
        8, 1, b'g', 0, 1, b's', 0, 0, // the signature, up to a multiple of eight
        0, 0, 0, 3, b'a', b'b', b'c', 0, // the body
    ];
    let message = Message::read(&mut Cursor::new(bytes)).unwrap();
    assert_eq!((message.kind, message.serial, message.reply_to), (Kind::Answer, 7, Some(258)));
    assert_eq!(message.body, [text("abc")]);
}

/// Another program writes what is read: whatever it is, it ends in a value or an error.
#[test]
fn broken_messages_are_errors_and_never_a_panic() {
    let whole = Message::call("to.me", "/a", "in.ter", "Face", everything()).to_bytes().unwrap();
    for length in 0..whole.len() {
        assert!(Message::read(&mut Cursor::new(&whole[..length])).is_err(), "{length} bytes of {}", whole.len());
    }
    let mut seed = 1u32;
    for _ in 0..20_000 {
        let mut bytes = whole.clone();
        for _ in 0..3 {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let at = seed as usize / 256 % bytes.len();
            bytes[at] = seed as u8;
        }
        let _ = Message::read(&mut Cursor::new(bytes));
    }
}

#[test]
fn types_that_are_none_are_errors() {
    let read = |types: &str| Reader { bytes: &[0; 64], at: 0, big: false }.values(types);
    for types in ["z", "a", "(", "()", "(y", "{", "{y}", "{yyy}", "a()", ")", "a{", &"a".repeat(200), &"(".repeat(200)]
    {
        assert!(read(types).is_err(), "{types}");
    }
    assert_eq!(read("").unwrap(), []);
    // A variant in a variant in a variant, without an end.
    let endless = [1, b'v', 0].repeat(1000);
    assert!(Reader { bytes: &endless, at: 0, big: false }.values("v").is_err());
}

#[test]
fn what_no_message_can_hold_is_not_written() {
    let written = |value: Value| Writer::default().value(&value);
    assert!(written(text("a\0b")).is_err());
    assert!(written(Value::Array("s".into(), vec![Value::U32(1)])).is_err(), "a number among texts");
    assert!(written(Value::Array(String::new(), vec![])).is_err());
    assert!(written(Value::Signature("y".repeat(256))).is_err());
}

#[test]
fn addresses_and_percents_are_read() {
    let list = "tcp:host=a,port=1;unix:guid=1,path=/run/a%20b;unix:abstract=/tmp/x,guid=2;unix:tmpdir=/tmp;";
    assert_eq!(addresses(list), [Address::Path(b"/run/a b".into()), Address::Abstract(b"/tmp/x".into())]);
    assert_eq!(percent_decoded("%e6%97%A5 100% %4 %zz"), "日 100% %4 %zz".as_bytes());
}

#[test]
fn an_option_is_found_by_its_name() {
    let options = Value::options([("a", Value::U32(1)), ("b", Value::Bool(true))]);
    assert_eq!(options.option("b"), Some(&Value::Bool(true)));
    assert_eq!(options.option("c"), None);
    assert_eq!(text("a").option("a"), None);
}
