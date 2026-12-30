//! Functions of the system's shared libraries. Each library is loaded when it
//! is first needed and then stays.

use std::ffi::{CStr, c_char, c_void};

#[cfg(any(target_os = "linux", target_os = "android"))]
mod system {
    use super::*;

    #[link(name = "dl")]
    unsafe extern "C" {
        fn dlopen(name: *const c_char, flags: std::ffi::c_int) -> *mut c_void;
        pub fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
    }

    pub unsafe fn load(name: *const c_char) -> *mut c_void {
        /// Finds every function the library needs when it is loaded, so that none is missing later.
        const RTLD_NOW: std::ffi::c_int = 2;
        // SAFETY: the caller vouches for the name.
        unsafe { dlopen(name, RTLD_NOW) }
    }
}

/// The renderer and the text are tested on Windows too.
#[cfg(windows)]
mod system {
    use super::*;

    #[link(name = "kernel32")]
    unsafe extern "system" {
        #[link_name = "LoadLibraryA"]
        pub fn load(name: *const c_char) -> *mut c_void;
        #[link_name = "GetProcAddress"]
        pub fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
    }
}

/// A library that is loaded, and is never unloaded.
#[derive(Clone, Copy)]
pub struct Library(*mut c_void);

impl Library {
    /// The library `name` of the system, such as `libwayland-client.so.0`. `None` when it has none.
    pub fn open(name: &CStr) -> Option<Library> {
        // SAFETY: the name ends with a zero. The library is one of the system's, whose code runs when it is loaded.
        let library = unsafe { system::load(name.as_ptr()) };
        (!library.is_null()).then_some(Library(library))
    }

    /// The address of its function `name`, null when it has none.
    pub fn find(self, name: &CStr) -> *const c_void {
        // SAFETY: the library is loaded, and the name ends with a zero.
        unsafe { system::dlsym(self.0, name.as_ptr()) }
    }
}

/// Declares a table of functions, each found by its name.
macro_rules! table {
    ($(#[$about:meta])* $see:vis $table:ident { $($field:ident = $name:literal: fn($($type:ty),* $(,)?) $(-> $answer:ty)?;)* }) => {
        $(#[$about])*
        $see struct $table { $($see $field: unsafe extern "system" fn($($type),*) $(-> $answer)?),* }

        impl $table {
            /// The table, or the name of the first function that `find` does not know.
            fn load(find: impl Fn(&std::ffi::CStr) -> *const std::ffi::c_void) -> Result<$table, &'static std::ffi::CStr> {
                Ok($table { $($field: {
                    let address = find($name);
                    if address.is_null() {
                        return Err($name);
                    }
                    // SAFETY: the declaration has the function's own signature.
                    unsafe {
                        std::mem::transmute::<
                            *const std::ffi::c_void,
                            unsafe extern "system" fn($($type),*) $(-> $answer)?,
                        >(address)
                    }
                }),* })
            }
        }
    };
}
pub(crate) use table;

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use std::ffi::c_int;

    use super::*;

    table! {
        /// Functions of the C library.
        Few {
            id = c"getpid": fn() -> c_int;
            sync = c"sync": fn();
        }
    }

    table! {
        /// One that it does not have.
        #[expect(dead_code, reason = "it is never made")]
        More {
            none = c"no_such_function_of_linux": fn() -> c_int;
        }
    }

    #[test]
    fn a_function_is_called_and_a_missing_one_or_library_is_named() {
        let library = Library::open(c"libc.so.6").expect("the C library");
        let few = Few::load(|name| library.find(name)).expect("both functions");
        // SAFETY: neither takes an argument.
        let id = unsafe {
            (few.sync)();
            (few.id)()
        };
        assert_eq!(id, std::process::id() as c_int);
        assert_eq!(More::load(|name| library.find(name)).err(), Some(c"no_such_function_of_linux"));
        assert!(Library::open(c"no-such-library-of-linux.so.1").is_none());
    }
}
