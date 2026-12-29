//! A connection to the X server through its library, for those that take nothing else: the driver of the GPU and the
//! library of layouts. The window has its own, so what it hears is never read by another thread.

use std::ffi::{CStr, c_char, c_int, c_void};
use std::{io, ptr};

use super::library::{Library, table};

table! {
    /// What is called of the library.
    Functions {
        connect = c"xcb_connect": fn(*const c_char, *mut c_int) -> *mut c_void;
        failed = c"xcb_connection_has_error": fn(*mut c_void) -> c_int;
        disconnect = c"xcb_disconnect": fn(*mut c_void);
    }
}

/// The connection of the library.
pub struct Connection {
    functions: Functions,
    raw: *mut c_void,
}

impl Connection {
    /// The connection to the display that the environment names.
    pub fn open() -> io::Result<Connection> {
        const NAME: &CStr = c"libxcb.so.1";
        let missing = || io::Error::new(io::ErrorKind::NotFound, "libxcb.so.1 is missing");
        let library = Library::open(NAME).ok_or_else(missing)?;
        let functions = Functions::load(|name| library.find(name)).map_err(|_| missing())?;
        // SAFETY: without a name the library takes it from the environment, and nothing asks for the screen.
        let raw = unsafe { (functions.connect)(ptr::null(), ptr::null_mut()) };
        let connection = Connection { functions, raw };
        // SAFETY: the connection is alive. The library gives one even when it failed.
        if raw.is_null() || unsafe { (connection.functions.failed)(raw) } != 0 {
            return Err(io::Error::new(io::ErrorKind::ConnectionRefused, "the X server lets its library not in"));
        }
        Ok(connection)
    }

    /// The `xcb_connection_t`.
    pub fn raw(&self) -> *mut c_void {
        self.raw
    }
}

impl Drop for Connection {
    fn drop(&mut self) {
        // SAFETY: the connection is alive, and is given back once.
        unsafe { (self.functions.disconnect)(self.raw) };
    }
}
