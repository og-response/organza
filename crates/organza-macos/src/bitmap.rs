//! Bitmap contexts over our own pixel buffers: the one place that makes them.

use crate::sys::Retained;
use crate::sys::core_graphics::{CGColorSpace, CGContext, CGImageAlphaInfo, CGImageByteOrder};

/// How the bytes of a bitmap are laid out.
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(target_os = "ios", allow(dead_code, reason = "a phone draws glyphs and pictures, and no PNGs"))]
pub enum Format {
    /// One byte of coverage per pixel, drawn in grey.
    Alpha,
    /// Premultiplied RGBA: red first in memory.
    Rgba,
    /// Premultiplied BGRA: blue first in memory, as the window and PNGs use.
    Bgra,
    /// As `Bgra`, with the alpha left out: every pixel counts as opaque.
    Bgrx,
}

/// Premultiplied, alpha last, 32-bit big-endian: R, G, B, A in memory.
const RGBA_PREMULTIPLIED: u32 = CGImageAlphaInfo::PremultipliedLast.0 | CGImageByteOrder::Order32Big.0;
/// Premultiplied, alpha first, 32-bit little-endian: B, G, R, A in memory.
const BGRA_PREMULTIPLIED: u32 = CGImageAlphaInfo::PremultipliedFirst.0 | CGImageByteOrder::Order32Little.0;
/// The same bytes with the alpha skipped.
const BGRX: u32 = CGImageAlphaInfo::NoneSkipFirst.0 | CGImageByteOrder::Order32Little.0;

impl Format {
    pub fn bytes_per_pixel(self) -> usize {
        match self {
            Format::Alpha => 1,
            Format::Rgba | Format::Bgra | Format::Bgrx => 4,
        }
    }

    fn bitmap_info(self) -> u32 {
        match self {
            Format::Alpha => CGImageAlphaInfo::Only.0,
            Format::Rgba => RGBA_PREMULTIPLIED,
            Format::Bgra => BGRA_PREMULTIPLIED,
            Format::Bgrx => BGRX,
        }
    }

    fn colour_space(self) -> Option<Retained<CGColorSpace>> {
        match self {
            Format::Alpha => CGColorSpace::device_gray(),
            Format::Rgba | Format::Bgra | Format::Bgrx => CGColorSpace::device_rgb(),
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
    let context =
        unsafe { CGContext::bitmap(pixels.as_mut_ptr(), width, height, bytes_per_row, &space, format.bitmap_info())? };
    Some(draw(&context))
}
