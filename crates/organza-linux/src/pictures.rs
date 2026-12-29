//! Pictures from files, decoded by gdk-pixbuf, which the desktops of Linux bring.

use std::ffi::CString;
use std::fs::File;
use std::io::{self, Read};
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

use organza::Image;
use organza_shell::covering::{Covering, MAX_PIXELS};

use crate::sys::pixbuf::{self, Pixbuf};

/// Decodes an image file to fill a box of `width` by `height` device pixels, as
/// [`organza::Fit::Cover`] shows it: it covers the box, and what stands out on two
/// sides is cut off, so no pixel is kept that is not seen. A smaller image is cut
/// and not enlarged. A photo is shown the way up that its file says.
///
/// gdk-pixbuf decodes it, and knows the formats that the system has loaders for:
/// PNG, JPEG and GIF, and often BMP, TIFF, WebP, SVG, HEIC and AVIF. An error where
/// the library is missing. Callable from any thread.
pub fn load_image_covering(path: &Path, width: u32, height: u32) -> io::Result<Image> {
    let mut start = Vec::new();
    // Opening the file says why it cannot be read, which the library does not.
    File::open(path)?.take(2).read_to_end(&mut start)?;
    let is_photo = start == [0xff, 0xd8];
    covering(path, is_photo, (width, height))
        .ok_or_else(|| io::Error::other(format!("could not decode {}", path.display())))
}

fn covering(path: &Path, is_photo: bool, wanted: (u32, u32)) -> Option<Image> {
    let functions = pixbuf::library()?;
    let path = CString::new(path.as_os_str().as_bytes()).ok()?;
    let size = pixbuf::size_of(functions, &path)?;
    // A JPEG is made smaller while it is decoded. All others are decoded whole.
    if !is_photo && u64::from(size.0) * u64::from(size.1) > MAX_PIXELS {
        return None;
    }
    // Only the decoded picture tells which way up it is, so this covers the box either way.
    let side = wanted.0.max(wanted.1);
    let mut picture = Pixbuf::read(functions, &path, Covering::new(size, (side, side))?.scaled)?.upright()?;
    let covering = Covering::new(picture.size(), wanted)?;
    if covering.scaled != picture.size() {
        picture = picture.scaled(covering.scaled)?;
    }
    covering.cut(&picture.premultiplied()?)
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;

    use super::*;

    /// A file in the folder for temporary files, which goes with this.
    struct Temporary(PathBuf);

    impl Temporary {
        fn new(name: &str, bytes: &[u8]) -> Temporary {
            let path = std::env::temp_dir().join(format!("organza-{}-{name}", std::process::id()));
            fs::write(&path, bytes).unwrap();
            Temporary(path)
        }
    }

    impl Drop for Temporary {
        fn drop(&mut self) {
            let _ = fs::remove_file(&self.0);
        }
    }

    /// A photo of 16 by 8 pixels whose left half is black and whose right half is white, and its `orientation`.
    fn photo(orientation: u8) -> Vec<u8> {
        let mut photo = b"\xff\xd8\xff\xe1\0\x22Exif\0\0MM\0\x2a\0\0\0\x08\0\x01\x01\x12\0\x03\0\0\0\x01\0".to_vec();
        photo.extend([orientation, 0, 0, 0, 0, 0, 0]);
        photo.extend(b"\xff\xdb\0\x43\0");
        photo.extend([16; 64]);
        photo.extend(b"\xff\xc0\0\x0b\x08\0\x08\0\x10\x01\x01\x11\0");
        photo.extend(b"\xff\xc4\0\x15\0\0\x02\0\0\0\0\0\0\0\0\0\0\0\0\0\0\x07\x08");
        photo.extend(b"\xff\xc4\0\x14\x10\x01\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0");
        photo.extend(b"\xff\xda\0\x08\x01\x01\0\0\x3f\0\x1f\x98\x07\xff\xd9");
        photo
    }

    #[test]
    fn a_photo_covers_its_box_the_right_way_up() {
        if pixbuf::library().is_none() {
            return;
        }
        for (orientation, size, is_black_first) in
            [(1, (16, 8), true), (3, (16, 8), false), (6, (8, 16), true), (8, (8, 16), false)]
        {
            let file = Temporary::new(&format!("{orientation}.jpg"), &photo(orientation));
            let image = load_image_covering(&file.0, 100, 100).expect("a photo");
            assert_eq!((image.width, image.height), (8, 8));
            let image = load_image_covering(&file.0, size.0, size.1).expect("a photo");
            assert_eq!((image.width, image.height), size, "orientation {orientation}");
            let (first, last) = (image.pixels[0], image.pixels[image.pixels.len() - 4]);
            assert_eq!((first < 9, last < 9), (is_black_first, !is_black_first), "{orientation}: {first}, {last}");
            let small = load_image_covering(&file.0, size.0 / 4, size.1 / 4).expect("a photo");
            assert_eq!((small.width, small.height), (size.0 / 4, size.1 / 4));
        }
    }

    #[test]
    fn a_clear_picture_is_premultiplied_and_other_files_are_errors() {
        let missing = load_image_covering(Path::new("/no/such/file.png"), 16, 16).unwrap_err();
        assert_eq!(missing.kind(), io::ErrorKind::NotFound);
        let file = Temporary::new("text.png", b"not a picture");
        assert!(load_image_covering(&file.0, 16, 16).unwrap_err().to_string().contains("text.png"));
        if pixbuf::library().is_none() {
            return;
        }
        // One pixel of (200, 100, 0) that is half clear.
        let png = b"\x89PNG\r\n\x1a\n\0\0\0\x0dIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89";
        let png = [&png[..], PIXEL, b"\0\0\0\0IEND\xaeB`\x82"].concat();
        let file = Temporary::new("clear.png", &png);
        let image = load_image_covering(&file.0, 16, 16).expect("a PNG");
        assert_eq!((image.width, image.height, &*image.pixels), (1, 1, &[100, 50, 0, 128][..]));
    }

    const PIXEL: &[u8] = b"\0\0\0\x10IDATx\x01\x01\x05\0\xfa\xff\0\xc8d\0\x80\x04\xd1\x01\xad\xc0\xbd\xc5\xe7";
}
