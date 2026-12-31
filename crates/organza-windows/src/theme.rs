//! Whether the system shows dark windows, and the title bar that follows it.

use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicU8, Ordering};

use crate::sys::Hwnd;
use crate::sys::win32::*;

const UNKNOWN: u8 = 0;
const LIGHT: u8 = 1;
const DARK: u8 = 2;

/// What the system said last.
static LOOK: AtomicU8 = AtomicU8::new(UNKNOWN);

/// Whether the system shows dark windows. A window keeps the answer up to date.
pub fn dark_appearance() -> bool {
    match LOOK.load(Ordering::Relaxed) {
        UNKNOWN => {
            ask();
            LOOK.load(Ordering::Relaxed) == DARK
        }
        look => look == DARK,
    }
}

/// Whether a window of this colour is a dark one.
pub(crate) fn is_dark(colour: organza::Color) -> bool {
    0.2126 * colour.r + 0.7152 * colour.g + 0.0722 * colour.b < 0.5
}

/// Asks the system again. Returns whether the answer is another one.
fn ask() -> bool {
    let look = if apps_are_dark() && !high_contrast() { DARK } else { LIGHT };
    LOOK.swap(look, Ordering::Relaxed) != look
}

/// Asks the system again, and gives `window` the title bar that goes with the
/// answer, unless the `material` behind it is dark or light by itself. Returns whether the answer changed.
pub(crate) fn follow(window: Hwnd, material: Option<bool>) -> bool {
    let changed = ask();
    look(window, material.unwrap_or_else(dark_appearance));
    changed
}

/// Makes the title bar of `window`, and the material behind it, dark or light.
pub(crate) fn look(window: Hwnd, dark: bool) {
    let dark = i32::from(dark);
    let set = |attribute| {
        // SAFETY: the attribute is a BOOL, and the size is its own.
        unsafe { DwmSetWindowAttribute(window, attribute, ptr::from_ref(&dark).cast::<c_void>(), 4) }
    };
    if set(DWMWA_USE_IMMERSIVE_DARK_MODE).0 < 0 {
        let _ = set(DWMWA_USE_IMMERSIVE_DARK_MODE_OLD);
    }
}

/// Whether the user chose dark for apps, in the system's settings.
fn apps_are_dark() -> bool {
    let path = wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let name = wide("AppsUseLightTheme");
    let (mut light, mut size) = (1_u32, 4_u32);
    // SAFETY: both texts end with a zero, and the value has room for the four bytes that are told.
    let status = unsafe {
        let value = ptr::from_mut(&mut light).cast::<c_void>();
        RegGetValueW(
            HKEY_CURRENT_USER,
            path.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_DWORD,
            ptr::null_mut(),
            value,
            &mut size,
        )
    };
    status == 0 && light == 0
}

/// Whether the user turned on a theme of high contrast, which is neither light nor dark.
fn high_contrast() -> bool {
    let size = size_of::<HIGHCONTRASTW>() as u32;
    let mut contrast = HIGHCONTRASTW { size, flags: 0, scheme: ptr::null_mut() };
    // SAFETY: the struct has the size that is told. The name of the scheme that it
    // points to afterwards is the system's, and is not read.
    let told = unsafe { SystemParametersInfoW(SPI_GETHIGHCONTRAST, size, ptr::from_mut(&mut contrast).cast(), 0) };
    told != 0 && contrast.flags & HCF_HIGHCONTRASTON != 0
}

/// Forgets what the system said, as if the user had chosen the other look since.
#[cfg(test)]
pub(crate) fn take_for_the_other() {
    LOOK.store(if dark_appearance() { LIGHT } else { DARK }, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_look_is_known_before_there_is_a_window_and_does_not_change_by_itself() {
        assert_eq!(dark_appearance(), apps_are_dark() && !high_contrast());
        assert!(!ask());
    }
}
