//! Images from encoded bytes, decoded by the system's image decoders, and
//! PNG encoding of images.

use std::io;
use std::path::Path;
use std::ptr;

use organza::{Image, MAX_IMAGE_SIDE};

use crate::sys::com::allow_any_thread;
use crate::sys::wic::{
    COLOR_EXIF, COLOR_PROFILE, CONTAINER_PNG, DECODE_ON_DEMAND, DITHER_NONE, ENCODE_NO_CACHE, EXIF_ADOBE_RGB,
    EXIF_SRGB, IStream, IWICBitmapFrameDecode, IWICBitmapSource, IWICColorContext, IWICFormatConverter,
    IWICImagingFactory, PALETTE_CUSTOM, PIXELS_BGRA, PIXELS_PRGBA, SEEK_FROM_END, SEEK_FROM_START, SHCreateMemStream,
    WICCreateImagingFactory_Proxy, WINCODEC_SDK_VERSION,
};
use crate::sys::{Com, Failed, Guid, HResult};

/// Decodes the first picture of PNG, JPEG, GIF, TIFF, BMP or ICO bytes, and of
/// WebP, HEIC and AVIF ones where Windows has their extension. `None` when the
/// system cannot decode them, or when the image has a side above
/// [`MAX_IMAGE_SIDE`] or more than 64 million pixels. The colours are those of
/// sRGB, whatever profile the file has. Callable from any thread.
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
        let canvas = gif_canvas(bytes).unwrap_or(Canvas { width, height, left: 0, top: 0 });
        let fits = |width: u32, height: u32| fits_decode_limit(width as usize, height as usize);
        if !fits(width, height) || !fits(canvas.width, canvas.height) {
            return Ok(None);
        }
        let rgba = match in_srgb(&factory, &frame, width, height) {
            Some(rgba) => rgba,
            None => premultiplied(&factory, &frame, width, height)?,
        };
        let whole = Canvas { width, height, left: 0, top: 0 };
        let rgba = if canvas == whole { rgba } else { canvas.with(&rgba, width) };
        Ok(Image::new(canvas.width, canvas.height, rgba))
    }
}

/// The pixels of `source`, premultiplied, red first. The size is within the limit.
fn premultiplied(
    factory: &IWICImagingFactory,
    source: &IWICBitmapSource,
    width: u32,
    height: u32,
) -> Result<Vec<u8>, Failed> {
    let pixels = converted(factory, source, &PIXELS_PRGBA)?;
    // At most 64 million pixels of four bytes, so the size is far below 4 GB.
    let mut rgba = vec![0u8; width as usize * height as usize * 4];
    // SAFETY: the buffer has the size that the call is told, which is that of all rows.
    unsafe { pixels.CopyPixels(ptr::null(), width * 4, rgba.len() as u32, rgba.as_mut_ptr()) }.ok("CopyPixels")?;
    Ok(rgba)
}

/// The pixels of `frame` with its colours brought to sRGB. `None` when the file
/// does not say that they are others, or the system cannot make use of what it says.
fn in_srgb(factory: &IWICImagingFactory, frame: &IWICBitmapFrameDecode, width: u32, height: u32) -> Option<Vec<u8>> {
    let from = colours_of(factory, frame).ok().flatten()?;
    // Unlike the decoders, the transform needs an apartment.
    allow_any_thread();
    let transformed = |source: &IWICBitmapSource| {
        // SAFETY: the transform keeps its own references to what it is given.
        let transform = unsafe {
            let to = Com::made("CreateColorContext", |out| factory.CreateColorContext(out))?;
            to.InitializeFromExifColorSpace(EXIF_SRGB).ok("InitializeFromExifColorSpace")?;
            let transform = Com::made("CreateColorTransformer", |out| factory.CreateColorTransformer(out))?;
            transform.Initialize(source, &*from, &*to, &PIXELS_BGRA).ok("IWICColorTransform::Initialize")?;
            transform
        };
        premultiplied(factory, &transform, width, height)
    };
    // A picture with a palette has to have its colours written out first. One for
    // print must not: its four inks are what the profile is about.
    transformed(frame).or_else(|_| transformed(&**converted(factory, frame, &PIXELS_BGRA)?)).ok()
}

/// What the file says about the colours of `frame`. `None` when that is nothing, or sRGB.
fn colours_of(
    factory: &IWICImagingFactory,
    frame: &IWICBitmapFrameDecode,
) -> Result<Option<Com<IWICColorContext>>, Failed> {
    /// More than a file has: it may say so by a profile and by a number.
    const MOST: u32 = 16;
    // SAFETY: the contexts are made before the call that fills them, and it is told how many there are.
    unsafe {
        let mut count = 0;
        frame.GetColorContexts(0, ptr::null(), &mut count).ok("GetColorContexts")?;
        let contexts = (0..count.min(MOST))
            .map(|_| Com::made("CreateColorContext", |out| factory.CreateColorContext(out)))
            .collect::<Result<Vec<_>, _>>()?;
        let places: Vec<_> = contexts.iter().map(Com::as_ptr).collect();
        frame.GetColorContexts(places.len() as u32, places.as_ptr(), &mut count).ok("GetColorContexts")?;
        let kind = |context: &IWICColorContext| {
            let (mut kind, mut space) = (0, 0);
            context.GetType(&mut kind).ok("GetType").ok()?;
            if kind == COLOR_EXIF {
                context.GetExifColorSpace(&mut space).ok("GetExifColorSpace").ok()?;
            }
            Some((kind, space))
        };
        let of = |wanted| contexts.iter().find(|context| kind(context) == Some(wanted)).cloned();
        match of((COLOR_PROFILE, 0)) {
            Some(profile) if is_srgb(&profile)? => Ok(None),
            Some(profile) => Ok(Some(profile)),
            None => Ok(of((COLOR_EXIF, EXIF_ADOBE_RGB))),
        }
    }
}

/// Whether an ICC profile names itself as the one of sRGB. The system does not
/// look further at such a profile either, but takes three times as long to do nothing.
fn is_srgb(profile: &IWICColorContext) -> Result<bool, Failed> {
    let mut size = 0;
    // SAFETY: the first call only asks for the size, and the second one gets a buffer of that size.
    let bytes = unsafe {
        profile.GetProfileBytes(0, ptr::null_mut(), &mut size).ok("GetProfileBytes")?;
        let mut bytes = vec![0u8; size as usize];
        profile.GetProfileBytes(size, bytes.as_mut_ptr(), &mut size).ok("GetProfileBytes")?;
        bytes
    };
    // The maker and the model of the device are at these places of the header.
    Ok(bytes.get(48..56) == Some(b"IEC sRGB"))
}

/// The whole picture of a GIF, and where its first frame is on it: a frame may cover a part only.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Canvas {
    width: u32,
    height: u32,
    left: u32,
    top: u32,
}

impl Canvas {
    /// The picture with the pixels of the frame, which is `width` wide, on it. The rest is clear.
    fn with(&self, frame: &[u8], width: u32) -> Vec<u8> {
        let mut whole = vec![0u8; self.width as usize * self.height as usize * 4];
        let (row, left) = (self.width as usize * 4, self.left as usize * 4);
        let below = whole.chunks_exact_mut(row).skip(self.top as usize);
        for (to, from) in below.zip(frame.chunks_exact(width as usize * 4)) {
            let to = to.get_mut(left..).unwrap_or_default();
            let shown = to.len().min(from.len());
            to[..shown].copy_from_slice(&from[..shown]);
        }
        whole
    }
}

/// The canvas of a GIF. `None` when the bytes are not one, or end before its first frame.
fn gif_canvas(bytes: &[u8]) -> Option<Canvas> {
    /// The bytes of the table of colours that the packed `flags` announce.
    fn table(flags: u8) -> usize {
        if flags & 0x80 == 0 { 0 } else { 3 << ((flags & 7) + 1) }
    }
    if !(bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a")) {
        return None;
    }
    let number = |at: usize| Some(u32::from(u16::from_le_bytes(*bytes.get(at..)?.first_chunk()?)));
    let (width, height) = (number(6)?, number(8)?);
    let mut at = 13 + table(*bytes.get(10)?);
    // An extension: its kind, and blocks that each begin with their length, up to an empty one.
    while *bytes.get(at)? == 0x21 {
        at += 2;
        while let length @ 1.. = usize::from(*bytes.get(at)?) {
            at += 1 + length;
        }
        at += 1;
    }
    let frame = *bytes.get(at)? == 0x2c && width > 0 && height > 0;
    frame.then_some(Canvas { width, height, left: number(at + 1)?, top: number(at + 3)? })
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

    /// `png` with an ICC `profile`, written without compression.
    fn with_profile(png: &[u8], profile: &[u8]) -> Vec<u8> {
        let sum = profile.iter().fold((1u32, 0u32), |(a, b), &byte| {
            let a = (a + u32::from(byte)) % 65521;
            (a, (b + a) % 65521)
        });
        let length = profile.len() as u16;
        let mut chunk = b"iCCPtest\0\0\x78\x01\x01".to_vec();
        chunk.extend(length.to_le_bytes());
        chunk.extend((!length).to_le_bytes());
        chunk.extend(profile);
        chunk.extend((sum.1 << 16 | sum.0).to_be_bytes());
        let check = !chunk.iter().fold(!0u32, |crc, &byte| {
            (0..8).fold(crc ^ u32::from(byte), |crc, _| if crc & 1 == 1 { crc >> 1 ^ 0xedb8_8320 } else { crc >> 1 })
        });
        // The signature and the size of the picture are 33 bytes. Then come two chunks, of 29 bytes,
        // that say the colours are those of sRGB, which a file with a profile does not.
        let (head, rest) = png.split_at(33);
        let rest = &rest[29..];
        [head, &(chunk.len() as u32 - 4).to_be_bytes(), &chunk, &check.to_be_bytes(), rest].concat()
    }

    /// The system's own profile of sRGB.
    fn srgb() -> Vec<u8> {
        let windows = std::env::var("SystemRoot").unwrap();
        std::fs::read(format!(r"{windows}\System32\spool\drivers\color\sRGB Color Space Profile.icm")).unwrap()
    }

    #[test]
    fn colours_with_a_profile_become_those_of_srgb() {
        let pixels = [[255, 0, 0, 255], [0, 0, 255, 255], [0, 255, 0, 255], [128, 128, 128, 255]].concat();
        let png = encode_png(&image(4, 1, &pixels)).unwrap();
        // A profile whose red is the blue of sRGB, and the other way round.
        let mut swapped = srgb();
        // Under its own name the system takes it for sRGB without a look.
        swapped[48..56].fill(0);
        let place =
            |profile: &[u8], tag: &[u8; 4]| (132..).step_by(12).find(|&at| profile[at..].starts_with(tag)).unwrap();
        let (red, blue) = (place(&swapped, b"rXYZ"), place(&swapped, b"bXYZ"));
        for byte in 4..12 {
            swapped.swap(red + byte, blue + byte);
        }
        let near = |bytes: &[u8], wanted: &[u8]| {
            let got = decode_image(bytes).expect("a PNG with a profile").pixels;
            let off = got.iter().zip(wanted).map(|(a, b)| a.abs_diff(*b)).max();
            assert!(off <= Some(3), "{got:?} is not {wanted:?}");
        };
        near(&with_profile(&png, &srgb()), &pixels);
        near(&with_profile(&png, &swapped), &[&pixels[4..8], &pixels[..4], &pixels[8..]].concat());
        near(&with_profile(&png, b"not a profile"), &pixels);
    }

    #[test]
    fn a_gif_has_the_size_of_the_whole_picture_with_its_first_frame_in_its_place() {
        // A picture of 4 by 3 with a comment, and a red frame of 1 by 1 at (2, 1).
        let gif = |left: u8| {
            let mut gif = b"GIF89a\x04\x00\x03\x00\x80\x00\x00\xff\x00\x00\x00\x00\x00!\xfe\x02hi\x01!\x00,".to_vec();
            gif.extend([left, 0, 1, 0, 1, 0, 1, 0, 0]);
            gif.extend(b"\x02\x02D\x01\x00;");
            gif
        };
        let found = decode_image(&gif(2)).expect("a GIF");
        assert_eq!((found.width, found.height), (4, 3));
        let red: Vec<usize> = (0..12).filter(|n| found.pixels[n * 4..][..4] == [255, 0, 0, 255]).collect();
        assert_eq!(red, [4 + 2], "the frame is at its place");
        assert_eq!(found.pixels.iter().filter(|&&byte| byte != 0).count(), 2, "and the rest is clear");
        let outside = decode_image(&gif(9)).expect("a GIF whose frame is off its picture");
        assert!((outside.width, outside.height) == (4, 3) && outside.pixels.iter().all(|&byte| byte == 0));
        for end in 0..gif(2).len() {
            let _ = decode_image(&gif(2)[..end]);
        }
        let huge = [&b"GIF89a\xff\xff\xff\xff"[..], &gif(2)[10..]].concat();
        assert!(decode_image(&huge).is_none(), "the limit is on the whole picture");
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
