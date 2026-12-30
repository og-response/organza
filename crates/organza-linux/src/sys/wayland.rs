//! The connection to the compositor, over the `libwayland-client` of the system:
//! the driver of the GPU draws into a window through the same connection.
//!
//! An object of the compositor is a [`Proxy`]. What a request takes is compared
//! with what its interface says, so that a caller needs no `unsafe`. The events
//! of all objects wait in one queue, in the order they came.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::ffi::{CStr, CString, c_char, c_int, c_void};
use std::os::fd::{AsRawFd, BorrowedFd, FromRawFd, OwnedFd, RawFd};
use std::{io, ptr, slice};

use super::library::{Library, table};
use super::poll::{self, Wait};
use crate::wayland::protocol::{self, Kind};

/// A request or an event: `wl_message`.
#[repr(C)]
pub struct Message {
    name: *const c_char,
    /// A letter for each argument, after the version that it came with.
    signature: *const c_char,
    /// The interface of each argument that is an object.
    types: *const Option<&'static Interface>,
}

/// What an object takes and says. It starts with a `wl_interface`.
#[repr(C)]
pub struct Interface {
    name: *const c_char,
    pub version: c_int,
    request_count: c_int,
    requests: *const Message,
    event_count: c_int,
    events: *const Message,
    pub kind: Kind,
}

// SAFETY: neither changes, and all that they point at is static.
unsafe impl Sync for Message {}
// SAFETY: as above.
unsafe impl Sync for Interface {}

/// The interfaces of the arguments of a message without objects, which are more than any has.
static NO_TYPES: [Option<&Interface>; 16] = [None; 16];

/// A message without objects.
pub const fn plain(name: &'static CStr, signature: &'static CStr) -> Message {
    Message { name: name.as_ptr(), signature: signature.as_ptr(), types: &raw const NO_TYPES as *const _ }
}

/// A message whose arguments have the interfaces `types`.
pub const fn with(
    name: &'static CStr,
    signature: &'static CStr,
    types: &'static [Option<&'static Interface>],
) -> Message {
    Message { name: name.as_ptr(), signature: signature.as_ptr(), types: types.as_ptr() }
}

pub const fn interface(
    kind: Kind,
    name: &'static CStr,
    version: c_int,
    requests: &'static [Message],
    events: &'static [Message],
) -> Interface {
    Interface {
        name: name.as_ptr(),
        version,
        request_count: requests.len() as c_int,
        requests: requests.as_ptr(),
        event_count: events.len() as c_int,
        events: events.as_ptr(),
        kind,
    }
}

impl Interface {
    /// Its name, as the compositor says it.
    pub fn name(&self) -> &'static CStr {
        // SAFETY: the name is static and ends with a zero.
        unsafe { CStr::from_ptr(self.name) }
    }

    fn request(&'static self, code: u32) -> &'static Message {
        // SAFETY: the requests are static, and as many as said.
        let requests = unsafe { slice::from_raw_parts(self.requests, self.request_count as usize) };
        &requests[code as usize]
    }
}

impl Message {
    /// The letters of its arguments, without the version and the marks of those that may be missing.
    fn letters(&self) -> impl Iterator<Item = u8> + use<> {
        // SAFETY: the signature is static and ends with a zero.
        let signature = unsafe { CStr::from_ptr(self.signature) }.to_bytes();
        signature.iter().copied().filter(|letter| letter.is_ascii_lowercase())
    }
}

/// `wl_argument`.
#[repr(C)]
#[derive(Clone, Copy)]
union Raw {
    int: i32,
    uint: u32,
    text: *const c_char,
    object: *mut c_void,
    array: *const Array,
}

/// `wl_array`.
#[repr(C)]
struct Array {
    size: usize,
    room: usize,
    data: *const u8,
}

/// Is told every event of an object: what it was set with, the object, the number of the event, its message and arguments.
type Dispatcher = unsafe extern "C" fn(*const c_void, *mut c_void, u32, *const Message, *const Raw) -> c_int;

table! {
    /// What is called of the library.
    Functions {
        connect = c"wl_display_connect": fn(*const c_char) -> *mut c_void;
        file = c"wl_display_get_fd": fn(*mut c_void) -> c_int;
        dispatch_pending = c"wl_display_dispatch_pending": fn(*mut c_void) -> c_int;
        prepare_read = c"wl_display_prepare_read": fn(*mut c_void) -> c_int;
        cancel_read = c"wl_display_cancel_read": fn(*mut c_void);
        read_events = c"wl_display_read_events": fn(*mut c_void) -> c_int;
        flush = c"wl_display_flush": fn(*mut c_void) -> c_int;
        roundtrip = c"wl_display_roundtrip": fn(*mut c_void) -> c_int;
        error = c"wl_display_get_error": fn(*mut c_void) -> c_int;
        protocol_error = c"wl_display_get_protocol_error": fn(*mut c_void, *mut *const Interface, *mut u32) -> u32;
        marshal = c"wl_proxy_marshal_array_flags": fn(*mut c_void, u32, *const Interface, u32, u32, *mut Raw) -> *mut c_void;
        add_dispatcher = c"wl_proxy_add_dispatcher": fn(*mut c_void, Dispatcher, *const c_void, *const c_void) -> c_int;
        version = c"wl_proxy_get_version": fn(*mut c_void) -> u32;
        destroy = c"wl_proxy_destroy": fn(*mut c_void);
    }
}

/// The connection of a program to its compositor. It stays until the program ends.
pub struct Connection {
    functions: Functions,
    display: *mut c_void,
    events: RefCell<VecDeque<Event>>,
    /// What the objects of each interface are set with, one for each that was needed.
    origins: RefCell<Vec<&'static Origin>>,
}

/// Where the events of an object belong.
struct Origin {
    connection: &'static Connection,
    interface: &'static Interface,
}

/// An object of the compositor. It is given back when this goes.
pub struct Proxy {
    connection: &'static Connection,
    raw: *mut c_void,
    interface: &'static Interface,
}

/// Which object it is. Another one may have the same when this one is gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Id(usize);

/// What a request is given.
#[derive(Clone, Copy)]
pub enum Arg<'a> {
    Int(i32),
    Uint(u32),
    /// A number with a part of 1/256.
    #[cfg(test)]
    Fixed(f64),
    Text(&'a str),
    Object(&'a Proxy),
    /// No text or object, where one may be missing.
    None,
    /// The place of the object that the request makes.
    New,
    File(BorrowedFd<'a>),
}

/// What an event says.
pub enum Value {
    Int(i32),
    Uint(u32),
    Fixed(f64),
    Text(Option<String>),
    Object(Option<Id>),
    New(Option<Proxy>),
    Bytes(Vec<u8>),
    File(Option<OwnedFd>),
}

/// Something that the compositor said.
pub struct Event {
    pub from: Id,
    pub kind: Kind,
    /// The number of the event: a constant of `protocol` whose name starts with `ON`.
    pub code: u32,
    values: Vec<Value>,
}

/// An event that has something else at the place `at` than its reader thinks.
fn other(at: usize) -> ! {
    panic!("an event of Wayland has another argument at {at}")
}

impl Event {
    pub fn int(&self, at: usize) -> i32 {
        if let Value::Int(value) = self.values[at] { value } else { other(at) }
    }

    pub fn uint(&self, at: usize) -> u32 {
        if let Value::Uint(value) = self.values[at] { value } else { other(at) }
    }

    pub fn fixed(&self, at: usize) -> f64 {
        if let Value::Fixed(value) = self.values[at] { value } else { other(at) }
    }

    pub fn text(&self, at: usize) -> Option<&str> {
        if let Value::Text(value) = &self.values[at] { value.as_deref() } else { other(at) }
    }

    pub fn object(&self, at: usize) -> Option<Id> {
        if let Value::Object(value) = self.values[at] { value } else { other(at) }
    }

    /// The numbers of an array.
    pub fn numbers(&self, at: usize) -> Vec<u32> {
        let Value::Bytes(bytes) = &self.values[at] else { other(at) };
        bytes.as_chunks().0.iter().map(|&number| u32::from_ne_bytes(number)).collect()
    }

    pub fn take_file(&mut self, at: usize) -> Option<OwnedFd> {
        if let Value::File(value) = &mut self.values[at] { value.take() } else { other(at) }
    }

    pub fn take_new(&mut self, at: usize) -> Option<Proxy> {
        if let Value::New(value) = &mut self.values[at] { value.take() } else { other(at) }
    }
}

/// Puts an event in the queue of its connection.
unsafe extern "C" fn dispatch(
    origin: *const c_void,
    target: *mut c_void,
    code: u32,
    message: *const Message,
    arguments: *const Raw,
) -> c_int {
    // SAFETY: `Connection::adopt` gave the origin, which is static. The library calls this with the message of the event, and with as many arguments of the kinds that its signature says. What they point
    // at is alive until this returns, and a file is this program's from now on.
    unsafe {
        let Origin { connection, interface } = *origin.cast::<Origin>();
        let letters = (*message).letters().enumerate();
        let values = letters.map(|(at, letter)| {
            let raw = *arguments.add(at);
            match letter {
                b'i' => Value::Int(raw.int),
                b'u' => Value::Uint(raw.uint),
                b'f' => Value::Fixed(f64::from(raw.int) / 256.),
                b's' => {
                    let text = (!raw.text.is_null()).then(|| CStr::from_ptr(raw.text).to_string_lossy().into_owned());
                    Value::Text(text)
                }
                b'o' => Value::Object((!raw.object.is_null()).then_some(Id(raw.object as usize))),
                b'n' => {
                    let made = *(*message).types.add(at);
                    let new = made.filter(|_| !raw.object.is_null());
                    Value::New(new.map(|made| connection.adopt(raw.object, made)))
                }
                b'a' => {
                    let array = &*raw.array;
                    let whole = array.size > 0 && !array.data.is_null();
                    Value::Bytes(if whole {
                        slice::from_raw_parts(array.data, array.size).to_vec()
                    } else {
                        Vec::new()
                    })
                }
                b'h' => Value::File((raw.int >= 0).then(|| OwnedFd::from_raw_fd(raw.int))),
                _ => unreachable!("a letter that no signature of Wayland has"),
            }
        });
        let values = values.collect();
        let event = Event { from: Id(target as usize), kind: interface.kind, code, values };
        connection.events.borrow_mut().push_back(event);
    }
    0
}

impl Connection {
    /// The connection to the compositor that the environment names. `None` when this is no session of Wayland.
    pub fn open() -> Option<&'static Connection> {
        let library = Library::open(c"libwayland-client.so.0")?;
        let functions = Functions::load(|name| library.find(name)).ok()?;
        // SAFETY: without a name the library takes it from the environment.
        let display = unsafe { (functions.connect)(ptr::null()) };
        let connection = Connection { functions, display, events: RefCell::default(), origins: RefCell::default() };
        // What the driver of the GPU has of the connection is never known to be gone, so the connection stays.
        (!display.is_null()).then(|| &*Box::leak(Box::new(connection)))
    }

    /// The `wl_display`, for the driver of the GPU.
    pub fn raw(&self) -> *mut c_void {
        self.display
    }

    /// The file that the events come from.
    pub fn file(&self) -> RawFd {
        // SAFETY: the connection is alive, as in all other calls.
        unsafe { (self.functions.file)(self.display) }
    }

    /// Takes over an object that the library made, whose events go to the queue from now on.
    ///
    /// # Safety
    ///
    /// The object is of this connection and this interface, and nothing else gives it back.
    unsafe fn adopt(&'static self, raw: *mut c_void, interface: &'static Interface) -> Proxy {
        let origin = ptr::from_ref(self.origin(interface)).cast();
        // SAFETY: the caller vouches for the object. What it is set with is static.
        unsafe { (self.functions.add_dispatcher)(raw, dispatch, origin, ptr::null()) };
        Proxy { connection: self, raw, interface }
    }

    fn origin(&'static self, interface: &'static Interface) -> &'static Origin {
        let mut origins = self.origins.borrow_mut();
        if let Some(origin) = origins.iter().find(|origin| ptr::eq(origin.interface, interface)) {
            return origin;
        }
        let origin = Box::leak(Box::new(Origin { connection: self, interface }));
        origins.push(origin);
        origin
    }

    /// Asks for the globals of the compositor, each of which is an event of what this returns.
    pub fn registry(&'static self) -> Proxy {
        const GET_REGISTRY: u32 = 1;
        self.display_request(GET_REGISTRY, &protocol::REGISTRY)
    }

    fn display_request(&'static self, code: u32, made: &'static Interface) -> Proxy {
        let mut place = Raw { object: ptr::null_mut() };
        // SAFETY: the request of a display takes only the place of what it makes, which is of the interface. The
        // library writes there what it made.
        unsafe {
            let raw = (self.functions.marshal)(self.display, code, made, 1, 0, &mut place);
            assert!(!raw.is_null(), "no memory is left for an object of Wayland");
            self.adopt(raw, made)
        }
    }

    /// The next event that came.
    pub fn next(&self) -> Option<Event> {
        self.events.borrow_mut().pop_front()
    }

    /// Whether an event waits.
    pub fn has_events(&self) -> bool {
        !self.events.borrow().is_empty()
    }

    /// Waits until the compositor has answered all that it was asked. The events wait in the queue then.
    pub fn roundtrip(&self) -> io::Result<()> {
        // SAFETY: as in `file`.
        self.check(unsafe { (self.functions.roundtrip)(self.display) })
    }

    /// Sends what was asked and takes in what the compositor said. It sleeps until something comes from it or from
    /// `others`, or until `until`; with events in the queue it does not.
    pub fn wait(&self, others: &[RawFd], until: Wait) -> io::Result<()> {
        let (f, display) = (&self.functions, self.display);
        // SAFETY: as in `file`. A read that was prepared is done or cancelled.
        unsafe {
            while (f.prepare_read)(display) != 0 {
                self.check((f.dispatch_pending)(display))?;
            }
            let has_more = (f.flush)(display) < 0 && io::Error::last_os_error().kind() == io::ErrorKind::WouldBlock;
            let until = if self.has_events() { Wait::Not } else { until };
            match poll::poll(self.file(), has_more, others, until) {
                Ok(true) => self.check((f.read_events)(display))?,
                Ok(false) => (f.cancel_read)(display),
                Err(err) => {
                    (f.cancel_read)(display);
                    return Err(err);
                }
            }
            self.check((f.dispatch_pending)(display))
        }
    }

    /// Sends what was asked.
    pub fn flush(&self) {
        // SAFETY: as in `file`. What the socket has no room for goes with the next call.
        unsafe { (self.functions.flush)(self.display) };
    }

    /// The error that ended the connection, when `answer` is that of a call that failed.
    fn check(&self, answer: c_int) -> io::Result<()> {
        if answer >= 0 {
            return Ok(());
        }
        // SAFETY: as in `file`. The interface is one of the static ones of this program or the library, and may be none.
        unsafe {
            let code = (self.functions.error)(self.display);
            let error = io::Error::from_raw_os_error(code);
            let (mut interface, mut id) = (ptr::null(), 0);
            let said = (self.functions.protocol_error)(self.display, &mut interface, &mut id);
            if interface.is_null() {
                return Err(io::Error::new(error.kind(), format!("the connection to the compositor ended: {error}")));
            }
            // Only what every `wl_interface` has is read: the library has its own.
            let name = CStr::from_ptr(*interface.cast::<*const c_char>()).to_string_lossy();
            Err(io::Error::other(format!("the compositor refused a request: error {said} of {name}")))
        }
    }
}

impl Proxy {
    pub fn id(&self) -> Id {
        Id(self.raw as usize)
    }

    /// The object, for the driver of the GPU.
    pub fn raw(&self) -> *mut c_void {
        self.raw
    }

    /// The version that it has, which may be lower than that of its interface here.
    pub fn version(&self) -> u32 {
        // SAFETY: the object is alive, as in all other calls.
        unsafe { (self.connection.functions.version)(self.raw) }
    }

    /// Sends the request `code`, which makes nothing.
    pub fn send(&self, code: u32, args: &[Arg<'_>]) {
        self.marshal(code, args, None, 0);
    }

    /// Sends the request `code`, which makes the object that this returns.
    pub fn make(&self, code: u32, args: &[Arg<'_>]) -> Proxy {
        let message = self.interface.request(code);
        let at = message.letters().position(|letter| letter == b'n').expect("a request that makes something");
        // SAFETY: there are as many types as letters.
        let made = unsafe { *message.types.add(at) }.expect("the interface of what a request makes");
        self.marshal(code, args, Some((made, self.version())), 0).expect("an object of the compositor")
    }

    /// Makes the object of this registry that the compositor calls `name`, of `version` at most.
    pub fn bind(&self, name: u32, interface: &'static Interface, version: u32) -> Proxy {
        let version = version.min(interface.version as u32);
        let called = interface.name().to_str().expect("a name in ASCII");
        let args = [Arg::Uint(name), Arg::Text(called), Arg::Uint(version), Arg::New];
        self.marshal(protocol::registry::BIND, &args, Some((interface, version)), 0)
            .expect("an object of the compositor")
    }

    /// The same as [`Proxy::end`], for a request that objects have from the version `since` on.
    pub fn release(self, code: u32, since: u32) {
        if self.version() >= since {
            self.end(code);
        }
    }

    /// Sends the request `code`, after which the object is gone.
    pub fn end(self, code: u32) {
        /// The library gives the object back once it sent the request.
        const DESTROY: u32 = 1;
        self.marshal(code, &[], None, DESTROY);
        std::mem::forget(self);
    }

    fn marshal(
        &self,
        code: u32,
        args: &[Arg<'_>],
        made: Option<(&'static Interface, u32)>,
        flags: u32,
    ) -> Option<Proxy> {
        let message = self.interface.request(code);
        let fits = |(arg, letter): (&Arg<'_>, u8)| match arg {
            Arg::Int(_) => letter == b'i',
            Arg::Uint(_) => letter == b'u',
            #[cfg(test)]
            Arg::Fixed(_) => letter == b'f',
            Arg::Text(_) => letter == b's',
            Arg::Object(_) => letter == b'o',
            Arg::None => matches!(letter, b's' | b'o'),
            Arg::New => letter == b'n',
            Arg::File(_) => letter == b'h',
        };
        let as_said = message.letters().count() == args.len() && args.iter().zip(message.letters()).all(fits);
        assert!(as_said, "a request of Wayland with other arguments than it takes");
        let text = |arg: &Arg<'_>| match arg {
            Arg::Text(text) => CString::new(text.replace('\0', "")).unwrap_or_default(),
            _ => CString::default(),
        };
        let texts: Vec<CString> = args.iter().map(text).collect();
        let raw = |(arg, text): (&Arg<'_>, &CString)| match *arg {
            Arg::Int(int) => Raw { int },
            Arg::Uint(uint) => Raw { uint },
            #[cfg(test)]
            Arg::Fixed(number) => Raw { int: (number * 256.).round() as i32 },
            Arg::Text(_) => Raw { text: text.as_ptr() },
            Arg::Object(proxy) => Raw { object: proxy.raw },
            Arg::None | Arg::New => Raw { object: ptr::null_mut() },
            Arg::File(file) => Raw { int: file.as_raw_fd() },
        };
        let mut raws: Vec<Raw> = args.iter().zip(&texts).map(raw).collect();
        let (interface, version) = made.map_or((ptr::null(), self.version()), |(made, version)| (made, version));
        // SAFETY: the object is alive, and the arguments are of the kinds that the request takes, as was compared.
        // What the request makes is of the interface that its message or the registry's caller says. The library
        // writes it to its place among the arguments.
        unsafe {
            let new = (self.connection.functions.marshal)(self.raw, code, interface, version, flags, raws.as_mut_ptr());
            made.filter(|_| !new.is_null()).map(|(made, _)| self.connection.adopt(new, made))
        }
    }
}

impl Drop for Proxy {
    fn drop(&mut self) {
        // SAFETY: the object is alive, and is given back once.
        unsafe { (self.connection.functions.destroy)(self.raw) };
    }
}
