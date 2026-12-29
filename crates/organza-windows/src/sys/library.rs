//! Functions of the system's libraries that few apps need. Each library is
//! loaded at the first call, not when the app starts.

use std::ffi::{CStr, c_void};

use super::Handle;

/// Only looks for the library in the system's own folder.
const LOAD_LIBRARY_SEARCH_SYSTEM32: u32 = 0x800;

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryExW(name: *const u16, reserved: Handle, flags: u32) -> Handle;
    fn GetProcAddress(library: Handle, name: *const std::ffi::c_char) -> *const c_void;
}

/// `text` as the system takes it: UTF-16 with a zero at the end.
pub fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// The address of the function `name` in the system's `library`, which is
/// loaded when it is not yet and then stays. `None` when this Windows has no such
/// library or function.
pub fn function(library: &str, name: &CStr) -> Option<*const c_void> {
    let library = wide(library);
    // SAFETY: the name ends with a zero, and the reserved argument is null.
    let loaded = unsafe { LoadLibraryExW(library.as_ptr(), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
    if loaded.is_null() {
        return None;
    }
    // SAFETY: the library is loaded and is never freed, and the name ends with a zero.
    let address = unsafe { GetProcAddress(loaded, name.as_ptr()) };
    (!address.is_null()).then_some(address)
}

/// Declares functions that are found at their first call. Each becomes an
/// `unsafe fn` of the same name, which answers `None` when this Windows lacks it.
macro_rules! late_functions {
    ($library:literal: $($(#[$about:meta])* fn $name:ident($($arg:ident: $type:ty),* $(,)?) -> $answer:ty;)*) => {
        $($(#[$about])*
        #[allow(non_snake_case, clippy::missing_safety_doc)]
        pub unsafe fn $name($($arg: $type),*) -> Option<$answer> {
            use std::sync::OnceLock;
            type Function = unsafe extern "system" fn($($type),*) -> $answer;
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
}
pub(crate) use late_functions;

#[cfg(test)]
mod tests {
    use super::*;

    late_functions! { "kernel32.dll":
        fn GetCurrentProcessId() -> u32;
        fn NoSuchFunctionOfWindows() -> u32;
    }

    #[test]
    fn a_function_is_called_and_a_missing_one_or_library_is_none() {
        // SAFETY: neither function takes an argument.
        let (id, missing) = unsafe { (GetCurrentProcessId(), NoSuchFunctionOfWindows()) };
        assert_eq!((id, missing), (Some(std::process::id()), None));
        assert!(function("no-such-library-of-windows.dll", c"Any").is_none());
    }
}
