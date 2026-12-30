//! The icon of a window, from the pixels that the app gives.

use std::{io, ptr};

use organza::WindowIcon;

use crate::sys::Handle;
use crate::sys::win32::*;

/// An icon that the system made for the app, freed with it.
pub(crate) struct Icon(Handle);

impl Icon {
    /// The icon with the pixels of `icon`.
    pub(crate) fn new(icon: &WindowIcon) -> io::Result<Icon> {
        let (width, height) = icon.size();
        let colours = in_the_systems_order(icon.rgba());
        // The system wants a mask too, a bit for each pixel in rows of whole
        // words. The alpha of the pixels takes its place.
        let mask = vec![0_u8; width.div_ceil(16) as usize * 2 * height as usize];
        // SAFETY: the mask and the colours have as many bytes as the size and the 32 bits of a pixel ask for.
        let made =
            unsafe { CreateIcon(ptr::null_mut(), width as i32, height as i32, 1, 32, mask.as_ptr(), colours.as_ptr()) };
        if made.is_null() { Err(io::Error::last_os_error()) } else { Ok(Icon(made)) }
    }

    /// The icon that the file of this program has, if any.
    pub(crate) fn of_program() -> Option<Icon> {
        let path = std::env::current_exe().ok()?;
        let path = wide(path.to_str()?);
        let mut icon = ptr::null_mut();
        // SAFETY: the path ends with a zero, and there is a place for one large icon.
        unsafe { ExtractIconExW(path.as_ptr(), 0, &mut icon, ptr::null_mut(), 1) };
        (!icon.is_null()).then_some(Icon(icon))
    }

    /// The system's icon. It lives as long as this one.
    pub(crate) fn handle(&self) -> Handle {
        self.0
    }
}

impl Drop for Icon {
    fn drop(&mut self) {
        DestroyIcon(self.0);
    }
}

/// RGBA as the system has it: BGRA.
fn in_the_systems_order(rgba: &[u8]) -> Vec<u8> {
    rgba.as_chunks().0.iter().flat_map(|[r, g, b, a]| [*b, *g, *r, *a]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pixels_are_in_the_systems_order() {
        assert_eq!(in_the_systems_order(&[1, 2, 3, 4, 5, 6, 7, 8]), [3, 2, 1, 4, 7, 6, 5, 8]);
    }

    #[test]
    fn an_icon_of_any_size_is_made() {
        for (width, height) in [(1, 1), (17, 3), (64, 64)] {
            let pixels =
                WindowIcon::new(width, height, vec![255; (width * height * 4) as usize]).expect("the size fits");
            assert!(!Icon::new(&pixels).expect("the system makes it").handle().is_null());
        }
    }
}
