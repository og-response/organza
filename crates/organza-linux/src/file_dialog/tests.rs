use std::io::{PipeReader, PipeWriter, pipe};
use std::thread;

use super::*;
use crate::dbus::Kind;

/// The two directions of a socket.
struct Duplex(PipeReader, PipeWriter);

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

fn text(text: &str) -> Value {
    Value::Text(text.into())
}

fn signal(path: &str, interface: &str, member: &str, body: Vec<Value>) -> Message {
    Message { kind: Kind::Signal, serial: 9, ..Message::call("", path, interface, member, body) }
}

fn response(path: &str, code: u32, uris: &[&str]) -> Message {
    let results = Value::options([("uris", Value::texts(uris.iter().copied()))]);
    signal(path, REQUEST, "Response", vec![Value::U32(code), results])
}

/// Plays the bus and the portal at the other end: greets, answers each call, and
/// sends `after` once the dialog is asked for. Gives that call.
fn portal(mut end: Duplex, after: Vec<Message>) -> Message {
    let mut greeting = [0; 24 + 1];
    end.read_exact(&mut greeting).unwrap();
    assert_eq!(&greeting, b"\0AUTH EXTERNAL 31303030\r\n", "the user 1000");
    end.write_all(b"OK 1234deadbeef\r\n").unwrap();
    let mut begin = [0; 7];
    end.read_exact(&mut begin).unwrap();
    assert_eq!(&begin, b"BEGIN\r\n");
    let mut asked = None;
    while asked.is_none() {
        let call = Message::read(&mut end).unwrap();
        let body = match call.member.as_str() {
            "Hello" => vec![text(":1.7")],
            "AddMatch" => vec![],
            _ => vec![Value::Path("/request/1".into())],
        };
        let answer = Message { serial: 1, reply_to: Some(call.serial), body, ..Message::new(Kind::Answer) };
        if call.interface == CHOOSER {
            asked = Some(call);
            // A response can be faster than the answer to the call.
            for message in &after {
                end.write_all(&message.to_bytes().unwrap()).unwrap();
            }
        }
        end.write_all(&answer.to_bytes().unwrap()).unwrap();
    }
    asked.unwrap()
}

/// What `dialog` gives when the portal sends `after`, and the call that the portal got.
fn choose(dialog: &FileDialog, after: Vec<Message>) -> (io::Result<Vec<PathBuf>>, Message) {
    let ((read_here, write_there), (read_there, write_here)) = (pipe().unwrap(), pipe().unwrap());
    let there = thread::spawn(move || portal(Duplex(read_there, write_there), after));
    let mut bus = Bus::greet(Duplex(read_here, write_here), 1000).unwrap();
    assert_eq!(bus.name(), ":1.7");
    (choose_files(&mut bus, "x11:2a", dialog), there.join().unwrap())
}

#[test]
fn the_portal_is_asked_and_its_files_come_back() {
    let folder = std::env::temp_dir();
    let dialog = FileDialog::open_many().title("Add").start_in(&folder).filter("Pictures", &["png", "7z"]);
    let other = response("/request/2", 0, &["file:///not-ours"]);
    let ours = response("/request/1", 0, &["file:///home/a%20b/%E6%97%A5.png", "file://host/c", "https://no.file/"]);
    let (files, call) = choose(&dialog, vec![other, ours]);
    assert_eq!(files.unwrap(), [PathBuf::from("/home/a b/日.png"), PathBuf::from("/c")]);
    assert_eq!((call.destination.as_str(), call.path.as_str(), call.member.as_str()), (PORTAL, OBJECT, "OpenFile"));
    let [parent, title, options] = call.body.as_slice() else { panic!("{:?}", call.body) };
    assert_eq!((parent, title), (&text("x11:2a"), &text("Add")));
    assert_eq!(options.option("multiple"), Some(&Value::Bool(true)));
    assert_eq!(options.option("directory"), None);
    let Some(Value::Array(_, bytes)) = options.option("current_folder") else { panic!("{options:?}") };
    assert_eq!((bytes.len(), bytes.last()), (folder.as_os_str().len() + 1, Some(&Value::Byte(0))));
    let globs = ["*.[pP][nN][gG]", "*.7[zZ]"].map(|glob| Value::Struct(vec![Value::U32(0), text(glob)]));
    let pictures = Value::Struct(vec![text("Pictures"), Value::Array("(us)".into(), globs.into())]);
    assert_eq!(options.option("filters"), Some(&Value::Array("(sa(us))".into(), vec![pictures])));
}

#[test]
fn each_kind_of_dialog_is_asked_for_as_what_it_is() {
    let asked = |dialog: FileDialog| choose(&dialog, vec![response("/request/1", 1, &[])]).1;
    let save = asked(FileDialog::save("a.txt"));
    assert_eq!((save.member.as_str(), save.body[2].option("current_name")), ("SaveFile", Some(&text("a.txt"))));
    let folder = asked(FileDialog::folder().filter("Not for folders", &["txt"]));
    assert_eq!((folder.member.as_str(), folder.body[2].option("directory")), ("OpenFile", Some(&Value::Bool(true))));
    assert_eq!(folder.body[2].option("filters"), None);
    assert_eq!(asked(FileDialog::open()).body[2], Value::options([("modal", Value::Bool(true))]));
}

#[test]
fn a_cancelled_dialog_gives_nothing_and_a_portal_that_ends_is_an_error() {
    let cancelled = response("/request/1", 1, &["file:///left"]);
    assert_eq!(choose(&FileDialog::open(), vec![cancelled]).0.unwrap(), Vec::<PathBuf>::new());
    let owner = |old: &str, new: &str| {
        let bus = "org.freedesktop.DBus";
        signal("/org/freedesktop/DBus", bus, "NameOwnerChanged", vec![text(PORTAL), text(old), text(new)])
    };
    let started = choose(&FileDialog::open(), vec![owner("", ":1.9"), response("/request/1", 0, &["file:///a"])]);
    assert_eq!(started.0.unwrap(), [PathBuf::from("/a")], "the portal may start at the call");
    let ended = choose(&FileDialog::open(), vec![owner(":1.9", "")]).0;
    assert_eq!(ended.unwrap_err().kind(), io::ErrorKind::ConnectionAborted);
}

/// The system's own bus carries the messages between the dialog and a portal that this test plays.
#[cfg(target_os = "linux")]
#[test]
fn a_real_bus_carries_the_dialog() {
    use std::io::{BufRead, BufReader};
    use std::process::{Command, Stdio};

    use crate::dbus;

    let daemon = Command::new("dbus-daemon")
        .args(["--session", "--nofork", "--print-address", "--address=unix:tmpdir=/tmp"])
        .stdout(Stdio::piped())
        .spawn();
    let mut daemon = match daemon {
        Ok(daemon) => daemon,
        Err(err) => {
            assert!(std::env::var_os("CI").is_none(), "dbus-daemon: {err}");
            return eprintln!("not tested, as there is no dbus-daemon: {err}");
        }
    };
    let mut address = String::new();
    BufReader::new(daemon.stdout.take().unwrap()).read_line(&mut address).unwrap();
    let connect = || dbus::connect(&dbus::addresses(address.trim())[0]).unwrap();
    let mut portal = connect();
    assert_eq!(portal.call_bus("RequestName", vec![text(PORTAL), Value::U32(0)]).unwrap(), [Value::U32(1)]);
    let mut bus = connect();
    let here = thread::spawn(move || choose_files(&mut bus, "", &FileDialog::save("ä.txt")));
    let call = loop {
        let message = portal.receive().unwrap();
        if message.kind == Kind::Call {
            break message;
        }
    };
    assert_eq!(call.body[2].option("current_name"), Some(&text("ä.txt")));
    let body = vec![Value::Path("/request/1".into())];
    let to = call.sender.clone();
    portal.send(Message { reply_to: Some(call.serial), destination: to, body, ..Message::new(Kind::Answer) }).unwrap();
    portal.send(response("/request/1", 0, &["file:///home/%C3%A4.txt"])).unwrap();
    assert_eq!(here.join().unwrap().unwrap(), [PathBuf::from("/home/ä.txt")]);
    daemon.kill().unwrap();
    daemon.wait().unwrap();
}
