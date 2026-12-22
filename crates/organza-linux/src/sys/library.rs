//! Functions of the system's shared libraries. Each library is loaded at the
//! first call and then stays.

use std::ffi::{CStr, c_char, c_int, c_void};

/// Finds every function the library needs when it is loaded, so that none is missing later.
const RTLD_NOW: c_int = 2;

#[link(name = "dl")]
unsafe extern "C" {
    fn dlopen(name: *const c_char, flags: c_int) -> *mut c_void;
    fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
}

/// The address of the function `name` in `library`, such as `libwayland-client.so.0`.
/// `None` when this system has no such library or function.
pub fn function(library: &CStr, name: &CStr) -> Option<*const c_void> {
    // SAFETY: both names end with a zero. The library is one of the system's,
    // whose code runs when it is loaded, and it is never unloaded.
    let address = unsafe {
        let loaded = dlopen(library.as_ptr(), RTLD_NOW);
        if loaded.is_null() {
            return None;
        }
        dlsym(loaded, name.as_ptr())
    };
    (!address.is_null()).then_some(address.cast_const())
}

/// Declares functions that are found at their first call. Each becomes an
/// `unsafe fn` of the same name, which answers `None` when this system lacks it.
macro_rules! late_functions {
    ($library:literal: $($(#[$about:meta])* fn $name:ident($($arg:ident: $type:ty),* $(,)?) $(-> $answer:ty)?;)*) => {
        $($(#[$about])*
        #[allow(non_snake_case, clippy::missing_safety_doc)]
        pub unsafe fn $name($($arg: $type),*) -> Option<late_functions!(@answer $($answer)?)> {
            use std::sync::OnceLock;
            type Function = unsafe extern "C" fn($($type),*) $(-> $answer)?;
            static FOUND: OnceLock<Option<Function>> = OnceLock::new();
            let found = (*FOUND.get_or_init(|| {
                let name = std::ffi::CStr::from_bytes_with_nul(concat!(stringify!($name), "\0").as_bytes()).ok()?;
                let address = $crate::sys::library::function($library, name)?;
                // SAFETY: the declaration has the function's own signature.
                Some(unsafe { std::mem::transmute::<*const std::ffi::c_void, Function>(address) })
            }))?;
            // SAFETY: the caller vouches for the arguments.
            Some(unsafe { found($($arg),*) })
        })*
    };
    (@answer) => { () };
    (@answer $answer:ty) => { $answer };
}
#[expect(unused_imports, reason = "the window, the renderer and the text will declare theirs")]
pub(crate) use late_functions;

#[cfg(test)]
mod tests {
    use super::*;

    late_functions! { c"libc.so.6":
        fn getpid() -> c_int;
        fn sync();
        fn no_such_function_of_linux() -> c_int;
    }

    #[test]
    fn a_function_is_called_and_a_missing_one_or_library_is_none() {
        // SAFETY: none of the functions takes an argument.
        let (id, nothing, missing) = unsafe { (getpid(), sync(), no_such_function_of_linux()) };
        assert_eq!((id, nothing, missing), (Some(std::process::id() as c_int), Some(()), None));
        assert!(function(c"no-such-library-of-linux.so.1", c"any").is_none());
    }
}
