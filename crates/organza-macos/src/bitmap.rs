//! Bitmap contexts over our own pixel buffers: the one place that makes them.

use objc2_core_foundation::CFRetained;
use objc2_core_graphics::{CGBitmapContextCreate, CGColorSpace, CGContext};

/// How the bytes of a bitmap are laid out.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Format {
    /// One byte of coverage per pixel, drawn in grey.
    Alpha,
    /// Premultiplied RGBA: red first in memory.
    Rgba,
    /// Premultiplied BGRA: blue first in memory, as the window and PNGs use.
    Bgra,
}

/// kCGImageAlphaOnly.
const ALPHA_ONLY: u32 = 7;
/// Premultiplied, alpha last, 32-bit big-endian: R, G, B, A in memory.
const RGBA_PREMULTIPLIED: u32 = 1 | (4 << 12);
/// Premultiplied, alpha first, 32-bit little-endian: B, G, R, A in memory.
const BGRA_PREMULTIPLIED: u32 = 2 | (2 << 12);

impl Format {
    pub fn bytes_per_pixel(self) -> usize {
        match self {
            Format::Alpha => 1,
            Format::Rgba | Format::Bgra => 4,
        }
    }

    fn bitmap_info(self) -> u32 {
        match self {
            Format::Alpha => ALPHA_ONLY,
            Format::Rgba => RGBA_PREMULTIPLIED,
            Format::Bgra => BGRA_PREMULTIPLIED,
        }
    }

    fn colour_space(self) -> Option<CFRetained<CGColorSpace>> {
        match self {
            Format::Alpha => CGColorSpace::new_device_gray(),
            Format::Rgba | Format::Bgra => CGColorSpace::new_device_rgb(),
        }
    }
}

/// Runs `draw` on a context that writes into `pixels`, a `width` by `height`
/// bitmap of `format`, rows from the top. `None` when the buffer is too small
/// or Core Graphics gives no context. The context is gone when this returns.
pub fn with_context<R>(
    pixels: &mut [u8],
    width: usize,
    height: usize,
    format: Format,
    draw: impl FnOnce(&CGContext) -> R,
) -> Option<R> {
    let bytes_per_row = width * format.bytes_per_pixel();
    if pixels.len() < bytes_per_row * height {
        return None;
    }
    let space = format.colour_space()?;
    // SAFETY: `pixels` holds `bytes_per_row * height` bytes, checked above, and
    // outlives the context, which is dropped before this function returns.
    let context = unsafe {
        CGBitmapContextCreate(
            pixels.as_mut_ptr().cast(),
            width,
            height,
            8,
            bytes_per_row,
            Some(&space),
            format.bitmap_info(),
        )?
    };
    Some(draw(&context))
}
