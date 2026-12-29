//! The part of gdk-pixbuf that reads a picture from a file, and the pictures it
//! makes, each owned by a type that gives it back.

use std::ffi::{CStr, c_char, c_int, c_void};
use std::sync::OnceLock;
use std::{ptr, slice};

use super::library::{Library, table};

/// An object of the library, of any kind.
type Object = *mut c_void;

/// `GDK_INTERP_BILINEAR`: a pixel of a picture that is made smaller is the mean of those it covers.
const BILINEAR: c_int = 2;

table! {
    /// The functions of the library, and one of GObject, which it is linked with.
    pub Functions {
        info = c"gdk_pixbuf_get_file_info": fn(*const c_char, *mut c_int, *mut c_int) -> *const c_void;
        read = c"gdk_pixbuf_new_from_file_at_scale": fn(*const c_char, c_int, c_int, c_int, *mut *mut c_void) -> Object;
        upright = c"gdk_pixbuf_apply_embedded_orientation": fn(Object) -> Object;
        scaled = c"gdk_pixbuf_scale_simple": fn(Object, c_int, c_int, c_int) -> Object;
        width = c"gdk_pixbuf_get_width": fn(Object) -> c_int;
        height = c"gdk_pixbuf_get_height": fn(Object) -> c_int;
        stride = c"gdk_pixbuf_get_rowstride": fn(Object) -> c_int;
        channels = c"gdk_pixbuf_get_n_channels": fn(Object) -> c_int;
        pixels = c"gdk_pixbuf_read_pixels": fn(Object) -> *const u8;
        release = c"g_object_unref": fn(Object);
    }
}

/// The library, loaded at the first call. `None` when this system has none, or one that is too old.
pub fn library() -> Option<&'static Functions> {
    static FOUND: OnceLock<Option<Functions>> = OnceLock::new();
    let open = || Library::open(c"libgdk_pixbuf-2.0.so.0");
    FOUND.get_or_init(|| open().and_then(|library| Functions::load(|name| library.find(name)).ok())).as_ref()
}

/// The width and the height of the picture in the file at `path`. `None` when there is no loader for it.
pub fn size_of(functions: &Functions, path: &CStr) -> Option<(u32, u32)> {
    let (mut width, mut height) = (0, 0);
    // SAFETY: the path ends with a zero, and the call writes two numbers. The format it returns is the library's own.
    let format = unsafe { (functions.info)(path.as_ptr(), &mut width, &mut height) };
    let size = (u32::try_from(width).ok()?, u32::try_from(height).ok()?);
    (!format.is_null() && size.0 > 0 && size.1 > 0).then_some(size)
}

/// A decoded picture.
pub struct Pixbuf {
    functions: &'static Functions,
    pixbuf: Object,
}

impl Pixbuf {
    /// The picture in the file at `path`, scaled to `size`.
    pub fn read(functions: &'static Functions, path: &CStr, size: (u32, u32)) -> Option<Pixbuf> {
        let (width, height) = sides(size)?;
        // SAFETY: the path ends with a zero. The call returns an owned picture or null, and takes no place for its error.
        let pixbuf = unsafe { (functions.read)(path.as_ptr(), width, height, 0, ptr::null_mut()) };
        Pixbuf::owned(functions, pixbuf)
    }

    fn owned(functions: &'static Functions, pixbuf: Object) -> Option<Pixbuf> {
        (!pixbuf.is_null()).then_some(Pixbuf { functions, pixbuf })
    }

    /// It the way up that its file says.
    pub fn upright(&self) -> Option<Pixbuf> {
        // SAFETY: the picture is alive. The call returns an owned one, which can be the same.
        Pixbuf::owned(self.functions, unsafe { (self.functions.upright)(self.pixbuf) })
    }

    /// It at another `size`.
    pub fn scaled(&self, size: (u32, u32)) -> Option<Pixbuf> {
        let (width, height) = sides(size)?;
        // SAFETY: the picture is alive and the sides are above zero. The call returns an owned one or null.
        Pixbuf::owned(self.functions, unsafe { (self.functions.scaled)(self.pixbuf, width, height, BILINEAR) })
    }

    /// Its width and height.
    pub fn size(&self) -> (u32, u32) {
        // SAFETY: the picture is alive.
        let (width, height) = unsafe { ((self.functions.width)(self.pixbuf), (self.functions.height)(self.pixbuf)) };
        (width.unsigned_abs(), height.unsigned_abs())
    }

    /// Its pixels as premultiplied RGBA.
    pub fn premultiplied(&self) -> Option<Vec<u8>> {
        let (width, height) = self.size();
        // SAFETY: the picture is alive.
        let (stride, channels, pixels) = unsafe {
            let functions = self.functions;
            ((functions.stride)(self.pixbuf), (functions.channels)(self.pixbuf), (functions.pixels)(self.pixbuf))
        };
        let (stride, channels) = (usize::try_from(stride).ok()?, usize::try_from(channels).ok()?);
        let row = width as usize * channels;
        if pixels.is_null() || !matches!(channels, 3 | 4) || row == 0 || stride < row || height == 0 {
            return None;
        }
        // The last row ends with its last pixel.
        // SAFETY: the picture has so many bytes, and it is neither changed nor freed while this borrows it.
        let bytes = unsafe { slice::from_raw_parts(pixels, stride * (height as usize - 1) + row) };
        let mut out = Vec::with_capacity(width as usize * height as usize * 4);
        for pixel in bytes.chunks(stride).flat_map(|line| line[..row].chunks_exact(channels)) {
            let alpha = pixel.get(3).copied().unwrap_or(255);
            let part = |colour: u8| ((u32::from(colour) * u32::from(alpha) + 127) / 255) as u8;
            out.extend([part(pixel[0]), part(pixel[1]), part(pixel[2]), alpha]);
        }
        Some(out)
    }
}

impl Drop for Pixbuf {
    fn drop(&mut self) {
        // SAFETY: this owns one reference to the picture, and gives it back once.
        unsafe { (self.functions.release)(self.pixbuf) }
    }
}

fn sides(size: (u32, u32)) -> Option<(c_int, c_int)> {
    Some((c_int::try_from(size.0).ok()?, c_int::try_from(size.1).ok()?))
}
