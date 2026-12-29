//! Images from encoded bytes, decoded by the system's image decoders, and
//! PNG encoding of images.

use std::io;
use std::path::Path;
use std::ptr;

use organza::{Image, MAX_IMAGE_SIDE};
use organza_shell::covering::Covering;

use crate::sys::com::allow_any_thread;
use crate::sys::library::wide;
use crate::sys::wic::{
    COLOR_EXIF, COLOR_PROFILE, CONTAINER_PNG, DECODE_ON_DEMAND, DITHER_NONE, ENCODE_NO_CACHE, EXIF_ADOBE_RGB,
    EXIF_SRGB, IStream, IWICBitmap, IWICBitmapFrameDecode, IWICBitmapSource, IWICColorContext, IWICFormatConverter,
    IWICImagingFactory, PALETTE_CUSTOM, PIXELS_BGR, PIXELS_BGRA, PIXELS_CMYK, PIXELS_GREY, PIXELS_PBGRA, PIXELS_PRGBA,
    PropVariant, PropVariantClear, SCALE_FANT, SEEK_FROM_END, SEEK_FROM_START, SHCreateMemStream, TWO_BYTES, factory,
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
    decode_image(&bytes).ok_or_else(|| undecodable(path))
}

/// Decodes an image to fill a box of `width` by `height` device pixels, as
/// [`organza::Fit::Cover`] shows it: it covers the box, and what stands out on
/// two sides is cut off, so no pixel is kept that is not seen. A smaller image
/// is cut and not enlarged. A photo is shown the way up that its file says, and
/// its own size does not matter. Otherwise it is as [`decode_image`].
pub fn decode_image_covering(bytes: &[u8], width: u32, height: u32) -> Option<Image> {
    covering(bytes, (width, height)).ok().flatten()
}

/// Decodes an image file to fill a box. See [`decode_image_covering`].
pub fn load_image_covering(path: &Path, width: u32, height: u32) -> io::Result<Image> {
    decode_image_covering(&std::fs::read(path)?, width, height).ok_or_else(|| undecodable(path))
}

fn undecodable(path: &Path) -> io::Error {
    io::Error::other(format!("could not decode {}", path.display()))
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

/// The first picture in the file whose bytes are `bytes`.
///
/// # Safety
///
/// The picture is gone before the bytes are: it is read from them when it is asked for its pixels.
unsafe fn first_frame(factory: &IWICImagingFactory, bytes: &[u8]) -> Result<Com<IWICBitmapFrameDecode>, Failed> {
    const TOO_LONG: Failed = Failed { what: "a file of 4 GB", code: HResult::NO_INTERFACE };
    let size = u32::try_from(bytes.len()).map_err(|_| TOO_LONG)?;
    // SAFETY: every call gets live interfaces and places for its answer. The caller keeps the bytes.
    unsafe {
        let stream = Com::made("CreateStream", |out| factory.CreateStream(out))?;
        stream.InitializeFromMemory(bytes.as_ptr(), size).ok("IWICStream::InitializeFromMemory")?;
        let decoder = Com::made("CreateDecoderFromStream", |out| {
            factory.CreateDecoderFromStream(&**stream, ptr::null(), DECODE_ON_DEMAND, out)
        })?;
        Com::made("GetFrame", |out| decoder.GetFrame(0, out))
    }
}

/// The width and the height of `source`.
fn size_of(source: &IWICBitmapSource) -> Result<(u32, u32), Failed> {
    let (mut width, mut height) = (0, 0);
    // SAFETY: the call writes two numbers.
    unsafe { source.GetSize(&mut width, &mut height) }.ok("GetSize")?;
    Ok((width, height))
}

/// The image in `bytes`. `None` when it is too large to decode.
fn decode(bytes: &[u8]) -> Result<Option<Image>, Failed> {
    let factory = factory()?;
    // SAFETY: the frame does not leave this function, and the bytes outlive it.
    let frame = unsafe { first_frame(&factory, bytes)? };
    let (width, height) = size_of(&frame)?;
    let whole = Canvas { width, height, left: 0, top: 0 };
    let canvas = gif_canvas(bytes).unwrap_or(whole);
    let fits = |width: u32, height: u32| fits_decode_limit(width as usize, height as usize);
    if !fits(width, height) || !fits(canvas.width, canvas.height) {
        return Ok(None);
    }
    let colours = colours_of(&factory, &frame).ok().flatten();
    let rgba = in_srgb(&factory, &frame, colours.as_deref(), &|source| premultiplied(&factory, source, width, height))?;
    let rgba = if canvas == whole { rgba } else { canvas.with(&rgba, width) };
    Ok(Image::new(canvas.width, canvas.height, rgba))
}

/// The image in `bytes` as it covers a box of `wanted`. `None` when what is seen of it is too large.
fn covering(bytes: &[u8], wanted: (u32, u32)) -> Result<Option<Image>, Failed> {
    let factory = factory()?;
    // SAFETY: the frame does not leave this function, and the bytes outlive it.
    let frame = unsafe { first_frame(&factory, bytes)? };
    let (width, height) = size_of(&frame)?;
    if gif_canvas(bytes).is_some_and(|canvas| canvas != Canvas { width, height, left: 0, top: 0 }) {
        // The frame is a part of the picture only.
        let Some(image) = decode(bytes)? else { return Ok(None) };
        return covered(&factory, &**in_memory(&factory, &image)?, None, wanted);
    }
    let orientation = orientation(&frame).unwrap_or(1);
    let wanted = if orientation < 5 { wanted } else { (wanted.1, wanted.0) };
    let colours = colours_of(&factory, &frame).ok().flatten();
    let image = covered(&factory, &frame, colours.as_deref(), wanted)?;
    Ok(image.and_then(|image| upright(image, orientation)))
}

/// `source`, whose colours are those of `colours`, as it covers a box of `wanted`.
fn covered(
    factory: &IWICImagingFactory,
    source: &IWICBitmapSource,
    colours: Option<&IWICColorContext>,
    wanted: (u32, u32),
) -> Result<Option<Image>, Failed> {
    let size = size_of(source)?;
    let Some(covering) = Covering::new(size, wanted) else { return Ok(None) };
    let (width, height) = covering.scaled;
    let whole = |source: &IWICBitmapSource| premultiplied(factory, source, width, height);
    let scaled = |source: &IWICBitmapSource| {
        // SAFETY: the scaler keeps its own reference to the source.
        unsafe {
            let scaler = Com::made("CreateBitmapScaler", |out| factory.CreateBitmapScaler(out))?;
            scaler.Initialize(source, width, height, SCALE_FANT).ok("IWICBitmapScaler::Initialize")?;
            Ok(scaler)
        }
    };
    let mut format = PIXELS_PBGRA;
    // SAFETY: the call writes the format.
    unsafe { source.GetPixelFormat(&mut format) }.ok("GetPixelFormat")?;
    let pixels = if size == covering.scaled {
        in_srgb(factory, source, colours, &whole)
    } else if [PIXELS_BGR, PIXELS_GREY, PIXELS_CMYK].contains(&format) {
        // A photo. Scaled first, there is less to do for the colours.
        in_srgb(factory, &**scaled(source)?, colours, &whole)
    } else {
        // The mean of pixels is right when their colours are written out and multiplied by the alpha.
        in_srgb(factory, source, colours, &|source| whole(&**scaled(&**converted(factory, source, &PIXELS_PBGRA)?)?))
    };
    Ok(covering.cut(&pixels?))
}

/// Which way up a photo is, as the number that the EXIF standard gives it, from 1 to 8. `None` when
/// the file does not say, and for formats whose decoder turns the picture itself.
fn orientation(frame: &IWICBitmapFrameDecode) -> Option<u16> {
    // SAFETY: the reader is alive, the names end with a zero, and the value is freed once after it was read.
    unsafe {
        let reader = Com::made("GetMetadataQueryReader", |out| frame.GetMetadataQueryReader(out)).ok()?;
        // Of a JPEG and of a TIFF.
        ["/app1/ifd/{ushort=274}", "/ifd/{ushort=274}"].iter().find_map(|name| {
            let mut value = PropVariant::default();
            reader.GetMetadataByName(wide(name).as_ptr(), &mut value).ok("GetMetadataByName").ok()?;
            // The number is in the lowest bytes.
            let number = (value.kind == TWO_BYTES).then_some(value.value[0] as u16);
            PropVariantClear(&mut value);
            number.filter(|number| (1..=8).contains(number))
        })
    }
}

/// `image` turned and mirrored so that a photo of this `orientation` is the right way up.
fn upright(image: Image, orientation: u16) -> Option<Image> {
    if orientation == 1 {
        return Some(image);
    }
    let (across, down) = (image.width as usize, image.height as usize);
    let (width, height) = if orientation < 5 { (across, down) } else { (down, across) };
    let from = image.pixels.as_chunks::<4>().0;
    let places = (0..height).flat_map(|y| (0..width).map(move |x| (x, y)));
    let pixels = places.flat_map(|(x, y)| {
        let (x, y) = if orientation < 5 { (x, y) } else { (y, x) };
        let x = if matches!(orientation, 2 | 3 | 7 | 8) { across - 1 - x } else { x };
        let y = if matches!(orientation, 3 | 4 | 6 | 7) { down - 1 - y } else { y };
        from[y * across + x]
    });
    Image::new(width as u32, height as u32, pixels.collect::<Vec<u8>>())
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

/// The pixels that `take` gets from `source` with its colours brought to sRGB from those that
/// `from` describes. They stay as they are when that is `None`, or the system cannot make use of it.
fn in_srgb(
    factory: &IWICImagingFactory,
    source: &IWICBitmapSource,
    from: Option<&IWICColorContext>,
    take: &dyn Fn(&IWICBitmapSource) -> Result<Vec<u8>, Failed>,
) -> Result<Vec<u8>, Failed> {
    let Some(from) = from else { return take(source) };
    // Unlike the decoders, the transform needs an apartment.
    allow_any_thread();
    let transformed = |source: &IWICBitmapSource| {
        // SAFETY: the transform keeps its own references to what it is given.
        let transform = unsafe {
            let to = Com::made("CreateColorContext", |out| factory.CreateColorContext(out))?;
            to.InitializeFromExifColorSpace(EXIF_SRGB).ok("InitializeFromExifColorSpace")?;
            let transform = Com::made("CreateColorTransformer", |out| factory.CreateColorTransformer(out))?;
            transform.Initialize(source, from, &*to, &PIXELS_BGRA).ok("IWICColorTransform::Initialize")?;
            transform
        };
        take(&transform)
    };
    // A picture with a palette has to have its colours written out first. One for
    // print must not: its four inks are what the profile is about.
    let written_out = |_| transformed(&**converted(factory, source, &PIXELS_BGRA)?);
    transformed(source).or_else(written_out).or_else(|_| take(source))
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

/// `image` for the system, which copies its pixels.
fn in_memory(factory: &IWICImagingFactory, image: &Image) -> Result<Com<IWICBitmap>, Failed> {
    let (width, height, size) = (image.width, image.height, image.pixels.len() as u32);
    // SAFETY: the call reads as many bytes as it is told, which are those of all rows.
    unsafe {
        Com::made("CreateBitmapFromMemory", |out| {
            let pixels = image.pixels.as_ptr();
            factory.CreateBitmapFromMemory(width, height, &PIXELS_PRGBA, width * 4, size, pixels, out)
        })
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
    use std::sync::Arc;

    use super::*;

    fn image(width: u32, height: u32, pixels: &[u8]) -> Image {
        Image { width, height, pixels: Arc::from(pixels) }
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

    /// An image whose left half is red and whose right half is blue.
    fn halves(width: u32, height: u32) -> Vec<u8> {
        let row = (0..width).flat_map(|x| if x < width / 2 { [255, 0, 0, 255] } else { [0, 0, 255, 255] });
        encode_png(&image(width, height, &row.collect::<Vec<_>>().repeat(height as usize))).unwrap()
    }

    #[test]
    fn a_box_is_covered_and_what_stands_out_is_cut_off_evenly() {
        for (from, to) in [((400, 200), (50, 50)), ((200, 400), (60, 40)), ((400, 200), (100, 10)), ((60, 40), (6, 4))]
        {
            let image = decode_image_covering(&halves(from.0, from.1), to.0, to.1).unwrap();
            assert_eq!((image.width, image.height), to, "{from:?}");
            let row = &image.pixels.as_chunks::<4>().0[..to.0 as usize];
            assert!(image.pixels.iter().skip(3).step_by(4).all(|&alpha| alpha == 255), "{from:?} covers all of it");
            let (left, right) = (row[1], row[row.len() - 2]);
            assert!(left[0] > 200 && left[2] < 50 && right[2] > 200 && right[0] < 50, "{left:?} {right:?}");
        }
        // Too small for the box: its middle in the shape of the box.
        let small = decode_image_covering(&halves(40, 20), 1000, 1000).unwrap();
        assert_eq!((small.width, small.height), (20, 20));
        assert!(decode_image_covering(b"not an image", 10, 10).is_none());
        let clear = [[200, 0, 0, 200], [0; 4], [0; 4], [200, 0, 0, 200]].concat();
        let mixed = decode_image_covering(&encode_png(&image(2, 2, &clear)).unwrap(), 1, 1).unwrap();
        assert!((98..=102).contains(&mixed.pixels[0]) && mixed.pixels[0] == mixed.pixels[3], "{:?}", mixed.pixels);
        // The frame of this GIF is one pixel of a picture of 4 by 3.
        let mut gif = b"GIF89a\x04\x00\x03\x00\x80\x00\x00\xff\x00\x00\x00\x00\x00,\x02\x00\x01\x00".to_vec();
        gif.extend(b"\x01\x00\x01\x00\x00\x02\x02D\x01\x00;");
        let whole = decode_image_covering(&gif, 400, 300).expect("a GIF");
        assert_eq!((whole.width, whole.height, whole.pixels[(4 + 2) * 4]), (4, 3, 255));
        let missing = load_image_covering(Path::new(r"C:\no\such\file.png"), 16, 16).unwrap_err();
        assert_eq!(missing.kind(), ErrorKind::NotFound);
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
        for (orientation, size, is_black_first) in
            [(1, (16, 8), true), (3, (16, 8), false), (6, (8, 16), true), (8, (8, 16), false)]
        {
            let image = decode_image_covering(&photo(orientation), size.0, size.1).expect("a photo");
            assert_eq!((image.width, image.height), size, "orientation {orientation}");
            let (first, last) = (image.pixels[0], image.pixels[image.pixels.len() - 4]);
            assert_eq!((first < 9, last < 9), (is_black_first, !is_black_first), "{orientation}: {first}, {last}");
            let small = decode_image_covering(&photo(orientation), size.0 / 4, size.1 / 4).expect("a photo");
            assert_eq!((small.width, small.height), (size.0 / 4, size.1 / 4));
            assert!((small.pixels[0] < 60) == is_black_first, "{:?}", small.pixels);
        }
    }

    #[test]
    fn a_picture_is_turned_and_mirrored_as_its_number_says() {
        let pixels: Vec<u8> = (1..=6).flat_map(|n| [n; 4]).collect();
        let turned = |orientation| {
            let image = upright(image(3, 2, &pixels), orientation).unwrap();
            assert_eq!((image.width, image.height), if orientation < 5 { (3, 2) } else { (2, 3) });
            image.pixels.iter().step_by(4).copied().collect::<Vec<_>>()
        };
        assert_eq!([turned(1), turned(2)], [[1, 2, 3, 4, 5, 6], [3, 2, 1, 6, 5, 4]]);
        assert_eq!([turned(3), turned(4)], [[6, 5, 4, 3, 2, 1], [4, 5, 6, 1, 2, 3]]);
        assert_eq!([turned(5), turned(6)], [[1, 4, 2, 5, 3, 6], [4, 1, 5, 2, 6, 3]]);
        assert_eq!([turned(7), turned(8)], [[6, 3, 5, 2, 4, 1], [3, 6, 2, 5, 1, 4]]);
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
        let covering = decode_image_covering(&with_profile(&png, &swapped), 1, 1).expect("the middle of it");
        assert_eq!((covering.width, covering.height), (1, 1));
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
