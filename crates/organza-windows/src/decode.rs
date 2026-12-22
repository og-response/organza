//! Images from encoded bytes, decoded by the system's image decoders, and
//! PNG encoding of images.

use std::io;
use std::path::Path;
use std::ptr;

use organza::{Image, MAX_IMAGE_SIDE};

use crate::sys::wic::{
    CONTAINER_PNG, DECODE_ON_DEMAND, DITHER_NONE, ENCODE_NO_CACHE, IStream, IWICBitmapSource, IWICFormatConverter,
    IWICImagingFactory, PALETTE_CUSTOM, PIXELS_BGRA, PIXELS_PRGBA, SEEK_FROM_END, SEEK_FROM_START, SHCreateMemStream,
    WICCreateImagingFactory_Proxy, WINCODEC_SDK_VERSION,
};
use crate::sys::{Com, Failed, Guid, HResult};

/// Decodes the first picture of PNG, JPEG, GIF, TIFF, BMP or ICO bytes, and of
/// WebP, HEIC and AVIF ones where Windows has their extension. `None` when the
/// system cannot decode them, or when the image has a side above
/// [`MAX_IMAGE_SIDE`] or more than 64 million pixels. Callable from any thread.
pub fn decode_image(bytes: &[u8]) -> Option<Image> {
    decode(bytes).ok().flatten()
}

/// Reads and decodes an image file. See [`decode_image`].
pub fn load_image(path: &Path) -> io::Result<Image> {
    let bytes = std::fs::read(path)?;
    decode_image(&bytes).ok_or_else(|| io::Error::other(format!("could not decode {}", path.display())))
}

/// Encodes an image as PNG bytes. Callable from any thread.
pub fn encode_png(image: &Image) -> io::Result<Vec<u8>> {
    let (w, h) = (image.width, image.height);
    if w > MAX_IMAGE_SIDE || h > MAX_IMAGE_SIDE {
        let reason = format!("an image of {w}x{h} pixels is too large: a side may be at most {MAX_IMAGE_SIDE} pixels");
        return Err(io::Error::new(io::ErrorKind::InvalidInput, reason));
    }
    if !image.is_well_formed() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "the pixels are not width * height * 4 bytes"));
    }
    let size = u32::try_from(image.pixels.len())
        .map_err(|_| io::Error::new(io::ErrorKind::InvalidInput, "the image has more than 4 GB of pixels"))?;
    Ok(encode(w, h, size, &image.pixels)?)
}

/// Whether an image of this size may be decoded: no side above
/// [`MAX_IMAGE_SIDE`], and at most 64 million pixels.
fn fits_decode_limit(width: usize, height: usize) -> bool {
    const MAX_PIXELS: usize = 64_000_000;
    let side = MAX_IMAGE_SIDE as usize;
    width <= side && height <= side && width.checked_mul(height).is_some_and(|n| n <= MAX_PIXELS)
}

/// The system's factory of decoders and encoders. It belongs to no thread.
fn factory() -> Result<Com<IWICImagingFactory>, Failed> {
    const WHAT: &str = "WICCreateImagingFactory";
    // SAFETY: the function writes an owned factory of the interface of this version.
    unsafe {
        Com::made(WHAT, |out| WICCreateImagingFactory_Proxy(WINCODEC_SDK_VERSION, out).unwrap_or(HResult::NO_INTERFACE))
    }
}

/// The pixels of `source` in `format`.
fn converted(
    factory: &IWICImagingFactory,
    source: &IWICBitmapSource,
    format: &Guid,
) -> Result<Com<IWICFormatConverter>, Failed> {
    // SAFETY: the converter keeps its own reference to the source, and the format is read during the call.
    unsafe {
        let converter = Com::made("CreateFormatConverter", |out| factory.CreateFormatConverter(out))?;
        converter
            .Initialize(source, format, DITHER_NONE, ptr::null(), 0., PALETTE_CUSTOM)
            .ok("IWICFormatConverter::Initialize")?;
        Ok(converter)
    }
}

/// The image in `bytes`. `None` when it is too large to decode.
fn decode(bytes: &[u8]) -> Result<Option<Image>, Failed> {
    let Ok(size) = u32::try_from(bytes.len()) else { return Ok(None) };
    let factory = factory()?;
    // SAFETY: every call gets live interfaces and places for its answer. The stream
    // reads `bytes`, which outlive it: nothing made here leaves this function.
    unsafe {
        let stream = Com::made("CreateStream", |out| factory.CreateStream(out))?;
        stream.InitializeFromMemory(bytes.as_ptr(), size).ok("IWICStream::InitializeFromMemory")?;
        let decoder = Com::made("CreateDecoderFromStream", |out| {
            factory.CreateDecoderFromStream(&**stream, ptr::null(), DECODE_ON_DEMAND, out)
        })?;
        let frame = Com::made("GetFrame", |out| decoder.GetFrame(0, out))?;
        let (mut width, mut height) = (0, 0);
        frame.GetSize(&mut width, &mut height).ok("GetSize")?;
        if !fits_decode_limit(width as usize, height as usize) {
            return Ok(None);
        }
        let pixels = converted(&factory, &frame, &PIXELS_PRGBA)?;
        // At most 64 million pixels of four bytes, so the size is far below 4 GB.
        let mut rgba = vec![0u8; width as usize * height as usize * 4];
        pixels.CopyPixels(ptr::null(), width * 4, rgba.len() as u32, rgba.as_mut_ptr()).ok("CopyPixels")?;
        Ok(Image::new(width, height, rgba))
    }
}

/// A PNG of `size` bytes of premultiplied RGBA `pixels`.
fn encode(width: u32, height: u32, size: u32, pixels: &[u8]) -> Result<Vec<u8>, Failed> {
    const NO_STREAM: Failed = Failed { what: "SHCreateMemStream", code: HResult::NO_INTERFACE };
    let factory = factory()?;
    // SAFETY: every call gets live interfaces and places for its answer. The bitmap
    // copies `size` bytes of `pixels`, and the format is written back by the encoder.
    unsafe {
        let stream = Com::from_raw(SHCreateMemStream(ptr::null(), 0).unwrap_or(ptr::null_mut())).ok_or(NO_STREAM)?;
        let bitmap = Com::made("CreateBitmapFromMemory", |out| {
            factory.CreateBitmapFromMemory(width, height, &PIXELS_PRGBA, width * 4, size, pixels.as_ptr(), out)
        })?;
        let straight = converted(&factory, &bitmap, &PIXELS_BGRA)?;
        let encoder = Com::made("CreateEncoder", |out| factory.CreateEncoder(&CONTAINER_PNG, ptr::null(), out))?;
        encoder.Initialize(&*stream, ENCODE_NO_CACHE).ok("IWICBitmapEncoder::Initialize")?;
        let frame = Com::made("CreateNewFrame", |out| encoder.CreateNewFrame(out, ptr::null_mut()))?;
        frame.Initialize(ptr::null()).ok("IWICBitmapFrameEncode::Initialize")?;
        frame.SetSize(width, height).ok("SetSize")?;
        let mut format = PIXELS_BGRA;
        frame.SetPixelFormat(&mut format).ok("SetPixelFormat")?;
        frame.WriteSource(&**straight, ptr::null()).ok("WriteSource")?;
        frame.Commit().ok("IWICBitmapFrameEncode::Commit")?;
        encoder.Commit().ok("IWICBitmapEncoder::Commit")?;
        contents(&stream)
    }
}

/// All the bytes of a stream in memory.
fn contents(stream: &IStream) -> Result<Vec<u8>, Failed> {
    let (mut length, mut read) = (0, 0);
    // SAFETY: the stream writes the places given, and at most the length of `bytes` into it.
    unsafe {
        stream.Seek(0, SEEK_FROM_END, &mut length).ok("IStream::Seek")?;
        stream.Seek(0, SEEK_FROM_START, ptr::null_mut()).ok("IStream::Seek")?;
        let mut bytes = vec![0u8; length as usize];
        stream.Read(bytes.as_mut_ptr().cast(), length as u32, &mut read).ok("IStream::Read")?;
        bytes.truncate(read as usize);
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use std::io::ErrorKind;
    use std::rc::Rc;

    use super::*;

    fn image(width: u32, height: u32, pixels: &[u8]) -> Image {
        Image { width, height, pixels: Rc::from(pixels) }
    }

    #[test]
    fn a_png_gives_back_its_pixels_in_the_same_order_clear_and_half_clear_ones_too() {
        let pixels = [
            [255, 0, 0, 255],
            [0, 255, 0, 255],
            [0, 0, 255, 255],
            [128, 64, 0, 128],
            [0, 0, 0, 0],
            [255, 255, 255, 255],
        ]
        .concat();
        let png = encode_png(&image(3, 2, &pixels)).unwrap();
        assert!(png.starts_with(b"\x89PNG\r\n\x1a\n") && png.ends_with(b"IEND\xaeB`\x82"), "a whole PNG file");
        let back = decode_image(&png).unwrap();
        assert_eq!((back.width, back.height, &*back.pixels), (3, 2, pixels.as_slice()));
    }

    #[test]
    fn a_gif_and_a_bmp_decode() {
        let gif = b"GIF89a\x01\x00\x01\x00\x80\x00\x00\xff\x00\x00\x00\x00\x00,\x00\x00\x00\x00\x01\x00\x01\x00\x00\x02\x02D\x01\x00;";
        assert_eq!(&*decode_image(gif).expect("a GIF").pixels, [255, 0, 0, 255]);
        let mut bmp = b"BM\x3a\0\0\0\0\0\0\0\x36\0\0\0\x28\0\0\0\x01\0\0\0\x01\0\0\0\x01\0\x18\0".to_vec();
        bmp.extend([0; 24]);
        bmp.extend([3, 2, 1, 0]);
        assert_eq!(&*decode_image(&bmp).expect("a BMP").pixels, [1, 2, 3, 255]);
    }

    #[test]
    fn bytes_that_are_not_an_image_or_are_cut_off_do_not_decode_or_crash() {
        assert!(decode_image(b"").is_none());
        assert!(decode_image(b"not an image").is_none());
        let png = encode_png(&image(2, 2, &[200; 16])).unwrap();
        for end in 0..png.len() {
            let _ = decode_image(&png[..end]);
        }
        assert!(decode_image(&png[..40]).is_none(), "a PNG without its pixels");
    }

    #[test]
    fn images_decode_on_threads_without_a_com_apartment_and_at_once() {
        let png = encode_png(&image(1, 1, &[1, 2, 3, 255])).unwrap();
        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    for _ in 0..20 {
                        assert_eq!(&*decode_image(&png).expect("the PNG").pixels, [1, 2, 3, 255]);
                    }
                });
            }
        });
    }

    #[test]
    fn load_image_reads_a_file_and_names_one_it_cannot_decode() {
        let path = std::env::temp_dir().join(format!("organza-decode-{}.png", std::process::id()));
        std::fs::write(&path, encode_png(&image(1, 1, &[9, 8, 7, 255])).unwrap()).unwrap();
        assert_eq!(&*load_image(&path).unwrap().pixels, [9, 8, 7, 255]);
        std::fs::write(&path, b"no").unwrap();
        let said = load_image(&path).unwrap_err().to_string();
        std::fs::remove_file(&path).unwrap();
        assert!(said.contains("organza-decode-"), "{said}");
        assert_eq!(load_image(&path).unwrap_err().kind(), ErrorKind::NotFound);
    }

    #[test]
    fn an_image_above_the_limits_is_neither_decoded_nor_encoded() {
        assert!(fits_decode_limit(8000, 8000) && fits_decode_limit(16_384, 1));
        assert!(!fits_decode_limit(8001, 8000) && !fits_decode_limit(1, 16_385));
        assert!(!fits_decode_limit(u32::MAX as usize, u32::MAX as usize));
        let long = image(16_385, 1, &vec![0; 16_385 * 4]);
        let err = encode_png(&long).unwrap_err();
        assert_eq!(err.kind(), ErrorKind::InvalidInput);
        assert!(err.to_string().contains("16385x1") && err.to_string().contains("16384"), "{err}");
        // The encoder itself takes it, so the decoder's own limit can be seen.
        let png = encode(16_385, 1, 16_385 * 4, &long.pixels).unwrap();
        assert!(decode_image(&png).is_none());
    }

    #[test]
    fn encode_png_rejects_pixels_of_the_wrong_length() {
        assert_eq!(encode_png(&image(2, 2, &[0; 15])).unwrap_err().kind(), ErrorKind::InvalidInput);
    }
}
