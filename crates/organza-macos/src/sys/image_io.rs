//! ImageIO: encoded images, and an image decoded at the size it is shown in.

use std::path::Path;
use std::ptr::null;

use super::core_foundation::{CFBoolean, CFData, CFDictionary, CFNumber, CFString, CFURL, cf_types, strings};
use super::core_graphics::CGImage;
use super::rc::Retained;

#[link(name = "ImageIO", kind = "framework")]
unsafe extern "C-unwind" {
    static kCGImageSourceShouldCache: &'static CFString;
    static kCGImageSourceCreateThumbnailFromImageAlways: &'static CFString;
    static kCGImageSourceCreateThumbnailWithTransform: &'static CFString;
    static kCGImageSourceThumbnailMaxPixelSize: &'static CFString;

    fn CGImageSourceCreateWithData(data: *const CFData, options: *const CFDictionary) -> *const CGImageSource;
    fn CGImageSourceCreateWithURL(url: *const CFURL, options: *const CFDictionary) -> *const CGImageSource;
    fn CGImageSourceCreateImageAtIndex(
        source: *const CGImageSource,
        index: usize,
        options: *const CFDictionary,
    ) -> *const CGImage;
    fn CGImageSourceCreateThumbnailAtIndex(
        source: *const CGImageSource,
        index: usize,
        options: *const CFDictionary,
    ) -> *const CGImage;
}

strings! {
    const IMAGE_STRINGS;

    /// Whether the source keeps the pixels it decoded.
    should_cache = kCGImageSourceShouldCache;
    /// Whether a small image is made of the image itself, and not of the one in the file, if there is one.
    from_image_always = kCGImageSourceCreateThumbnailFromImageAlways;
    /// Whether a small image is turned as the file says the camera was held.
    with_transform = kCGImageSourceCreateThumbnailWithTransform;
    /// The longer side of a small image, at most.
    max_pixel_size = kCGImageSourceThumbnailMaxPixelSize;
}

cf_types! {
    /// Encoded images that are not decoded yet.
    CGImageSource;
}

impl CGImageSource {
    /// The images in `bytes`, which are copied. `None` when there is nothing to read.
    pub fn from_bytes(bytes: &[u8]) -> Option<Retained<CGImageSource>> {
        // SAFETY: the data is live, and the source keeps it. No options are the usual ones. The answer is owned.
        unsafe { Retained::from_owned(CGImageSourceCreateWithData(&*CFData::from_slice(bytes), null())) }
    }

    /// The images in a file, which is read when an image is decoded.
    pub fn from_file(path: &Path) -> Option<Retained<CGImageSource>> {
        let url = CFURL::of_file(path)?;
        // SAFETY: as in `from_bytes`.
        unsafe { Retained::from_owned(CGImageSourceCreateWithURL(&*url, null())) }
    }

    /// The first image as it is in the file.
    #[cfg(target_os = "ios")]
    pub fn image(&self) -> Option<Retained<CGImage>> {
        // SAFETY: the source is live, and no options are the usual ones. The answer is owned.
        unsafe { Retained::from_owned(CGImageSourceCreateImageAtIndex(self, 0, null())) }
    }

    /// How many times longer the longer side of the first image is than the shorter one. Nothing is decoded for it.
    pub fn aspect(&self) -> Option<f64> {
        // SAFETY: the source is live. No options are the usual ones, and the image is decoded only when it is drawn. The
        // answer is owned.
        let image = unsafe { Retained::from_owned(CGImageSourceCreateImageAtIndex(self, 0, null())) }?;
        let (width, height) = (image.width() as f64, image.height() as f64);
        (width > 0. && height > 0.).then(|| (width / height).max(height / width))
    }

    /// The first image, upright, with its longer side at most `side` pixels. A smaller one keeps its size.
    pub fn image_within(&self, side: u32) -> Option<Retained<CGImage>> {
        let side = CFNumber::from_i32(i32::try_from(side).unwrap_or(i32::MAX));
        let options = CFDictionary::pairs([
            (max_pixel_size(), &side),
            (from_image_always(), CFBoolean::of(true)),
            (with_transform(), CFBoolean::of(true)),
            (should_cache(), CFBoolean::of(false)),
        ]);
        // SAFETY: the source and the options are live, and each value is of the type its key takes. The answer is
        // owned.
        unsafe { Retained::from_owned(CGImageSourceCreateThumbnailAtIndex(self, 0, &*options)) }
    }
}
