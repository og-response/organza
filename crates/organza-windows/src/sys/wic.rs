//! The Windows Imaging Component: the system's decoders of pictures and its PNG
//! encoder. Its library is loaded at the first picture.

use std::ffi::c_void;

use super::com::{Com, Failed, Guid, HResult, IUnknown, interface};
use super::library::late_functions;

/// The version of the interfaces below.
const WINCODEC_SDK_VERSION: u32 = 0x0237;

/// Four bytes a pixel: red, green, blue and alpha, the colours multiplied by the alpha.
pub const PIXELS_PRGBA: Guid = Guid::new(0x3cc4a650_a527_4d37_a916_3142c7ebedba);
/// Four bytes a pixel: blue, green, red and alpha, the colours not multiplied.
pub const PIXELS_BGRA: Guid = Guid::new(0x6fddc324_4e03_4bfe_b185_3d77768dc90f);
/// Four bytes a pixel: blue, green, red and alpha, the colours multiplied by the alpha.
pub const PIXELS_PBGRA: Guid = Guid::new(0x6fddc324_4e03_4bfe_b185_3d77768dc910);
/// Three bytes a pixel: blue, green and red.
pub const PIXELS_BGR: Guid = Guid::new(0x6fddc324_4e03_4bfe_b185_3d77768dc90c);
/// One byte a pixel, from black to white.
pub const PIXELS_GREY: Guid = Guid::new(0x6fddc324_4e03_4bfe_b185_3d77768dc908);
/// Four bytes a pixel: the inks of a printer.
pub const PIXELS_CMYK: Guid = Guid::new(0x6fddc324_4e03_4bfe_b185_3d77768dc91c);
/// A PNG file.
pub const CONTAINER_PNG: Guid = Guid::new(0x1b7cfaf4_713f_473c_bbcd_6137425faeaf);

/// The colours of a picture are described by an ICC profile.
pub const COLOR_PROFILE: u32 = 1;
/// The colours of a picture are described by a number of the EXIF standard.
pub const COLOR_EXIF: u32 = 2;
/// The number of sRGB.
pub const EXIF_SRGB: u32 = 1;
/// The number of Adobe RGB.
pub const EXIF_ADOBE_RGB: u32 = 2;

/// Reads the parts of a file when they are needed.
pub const DECODE_ON_DEMAND: u32 = 0;
/// No dithering.
pub const DITHER_NONE: u32 = 0;
/// No palette of the converter's own.
pub const PALETTE_CUSTOM: u32 = 0;
/// A pixel of a scaled picture is the mean of the area that it covers.
pub const SCALE_FANT: u32 = 3;
/// The encoder keeps nothing.
pub const ENCODE_NO_CACHE: u32 = 2;
/// A place from the start of a stream.
pub const SEEK_FROM_START: u32 = 0;
/// A place from the end of a stream.
pub const SEEK_FROM_END: u32 = 2;

late_functions! { "windowscodecs.dll":
    /// Makes the factory. Unlike the class of the same name, it needs no COM apartment.
    fn WICCreateImagingFactory_Proxy(version: u32, factory: *mut *mut IWICImagingFactory) -> HResult;
}

/// The system's factory of decoders and encoders. It belongs to no thread.
pub fn factory() -> Result<Com<IWICImagingFactory>, Failed> {
    const WHAT: &str = "WICCreateImagingFactory";
    // SAFETY: the function writes an owned factory of the interface of this version.
    unsafe {
        Com::made(WHAT, |out| WICCreateImagingFactory_Proxy(WINCODEC_SDK_VERSION, out).unwrap_or(HResult::NO_INTERFACE))
    }
}

late_functions! { "shlwapi.dll":
    /// A stream in memory that starts with a copy of `size` bytes and grows. Null when there is no memory.
    fn SHCreateMemStream(bytes: *const u8, size: u32) -> *mut IStream;
}

interface! {
    /// Bytes read or written one after another.
    ISequentialStream, ISequentialStreamVtable: IUnknown, 0x0c733a30_2a1c_11ce_ade5_00aa0044773d {
        fn Read(to: *mut c_void, size: u32, read: *mut u32) -> HResult;
        fn Write(from: *const c_void, size: u32, written: *mut u32) -> HResult;
    }
}

interface! {
    /// Bytes with a place that can be moved.
    IStream, IStreamVtable: ISequentialStream, 0x0000000c_0000_0000_c000_000000000046 {
        fn Seek(by: i64, from: u32, place: *mut u64) -> HResult;
        fn SetSize(size: u64) -> HResult;
        fn CopyTo(to: *const IStream, size: u64, read: *mut u64, written: *mut u64) -> HResult;
        fn Commit(flags: u32) -> HResult;
        fn Revert() -> HResult;
        fn LockRegion(at: u64, size: u64, kind: u32) -> HResult;
        fn UnlockRegion(at: u64, size: u64, kind: u32) -> HResult;
        fn Stat(stat: *mut c_void, flags: u32) -> HResult;
        fn Clone(stream: *mut *mut IStream) -> HResult;
    }
}

interface! {
    /// A stream over a file, another stream or memory.
    IWICStream, IWICStreamVtable: IStream, 0x135ff860_22b7_4ddf_b0f6_218f4f299a43 {
        fn InitializeFromIStream(stream: *const IStream) -> HResult;
        fn InitializeFromFilename(name: *const u16, access: u32) -> HResult;
        fn InitializeFromMemory(bytes: *const u8, size: u32) -> HResult;
        fn InitializeFromIStreamRegion(stream: *const IStream, at: u64, size: u64) -> HResult;
    }
}

interface! {
    /// Anything that has pixels.
    IWICBitmapSource, IWICBitmapSourceVtable: IUnknown, 0x00000120_a8f2_4877_ba0a_fd2b6645fb94 {
        fn GetSize(width: *mut u32, height: *mut u32) -> HResult;
        fn GetPixelFormat(format: *mut Guid) -> HResult;
        fn GetResolution(x: *mut f64, y: *mut f64) -> HResult;
        fn CopyPalette(palette: *const c_void) -> HResult;
        fn CopyPixels(part: *const c_void, stride: u32, size: u32, pixels: *mut u8) -> HResult;
    }
}

interface! {
    /// What the numbers of a colour mean.
    IWICColorContext, IWICColorContextVtable: IUnknown, 0x3c613a02_34b2_44ea_9a7c_45aea9c6fd6d {
        fn InitializeFromFilename(name: *const u16) -> HResult;
        fn InitializeFromMemory(profile: *const u8, size: u32) -> HResult;
        fn InitializeFromExifColorSpace(space: u32) -> HResult;
        fn GetType(kind: *mut u32) -> HResult;
        fn GetProfileBytes(size: u32, profile: *mut u8, actual: *mut u32) -> HResult;
        fn GetExifColorSpace(space: *mut u32) -> HResult;
    }
}

interface! {
    /// The pixels of another source with the colours of another meaning.
    IWICColorTransform, IWICColorTransformVtable: IWICBitmapSource, 0xb66f034f_d0e2_40ab_b436_6de39e321a94 {
        fn Initialize(
            source: *const IWICBitmapSource, from: *const IWICColorContext, to: *const IWICColorContext,
            format: *const Guid,
        ) -> HResult;
    }
}

/// `VT_UI2`: a value is a number of two bytes.
pub const TWO_BYTES: u16 = 18;

/// `PROPVARIANT`: a value of one of many kinds.
#[repr(C)]
#[derive(Default)]
pub struct PropVariant {
    /// What it is.
    pub kind: u16,
    pub reserved: [u16; 3],
    /// It, or where it is.
    pub value: [usize; 2],
}

late_functions! { "ole32.dll":
    /// Frees what a value owns.
    fn PropVariantClear(value: *mut PropVariant) -> HResult;
}

interface! {
    /// What a file says of a picture beside its pixels.
    IWICMetadataQueryReader, IWICMetadataQueryReaderVtable: IUnknown, 0x30989668_e1c9_4597_b395_458eedb808df {
        fn GetContainerFormat(format: *mut Guid) -> HResult;
        fn GetLocation(size: u32, place: *mut u16, actual: *mut u32) -> HResult;
        fn GetMetadataByName(name: *const u16, value: *mut PropVariant) -> HResult;
        fn GetEnumerator(names: *mut *mut c_void) -> HResult;
    }
}

interface! {
    /// One picture of a file.
    IWICBitmapFrameDecode, IWICBitmapFrameDecodeVtable: IWICBitmapSource, 0x3b16811b_6a43_4ec9_a813_3d930c13b940 {
        fn GetMetadataQueryReader(reader: *mut *mut IWICMetadataQueryReader) -> HResult;
        fn GetColorContexts(count: u32, contexts: *const *mut IWICColorContext, actual: *mut u32) -> HResult;
        fn GetThumbnail(thumbnail: *mut *mut IWICBitmapSource) -> HResult;
    }
}

interface! {
    /// Pixels in memory.
    IWICBitmap, IWICBitmapVtable: IWICBitmapSource, 0x00000121_a8f2_4877_ba0a_fd2b6645fb94 {
        fn Lock(part: *const c_void, flags: u32, lock: *mut *mut c_void) -> HResult;
        fn SetPalette(palette: *const c_void) -> HResult;
        fn SetResolution(x: f64, y: f64) -> HResult;
    }
}

interface! {
    /// The pixels of another source in another format.
    IWICFormatConverter, IWICFormatConverterVtable: IWICBitmapSource, 0x00000301_a8f2_4877_ba0a_fd2b6645fb94 {
        fn Initialize(
            source: *const IWICBitmapSource, format: *const Guid, dither: u32, palette: *const c_void, alpha: f64,
            translate: u32,
        ) -> HResult;
        fn CanConvert(from: *const Guid, to: *const Guid, can: *mut i32) -> HResult;
    }
}

interface! {
    /// A file that is read.
    IWICBitmapDecoder, IWICBitmapDecoderVtable: IUnknown, 0x9edde9e7_8dee_47ea_99df_e6faf2ed44bf {
        fn QueryCapability(stream: *const IStream, capability: *mut u32) -> HResult;
        fn Initialize(stream: *const IStream, options: u32) -> HResult;
        fn GetContainerFormat(format: *mut Guid) -> HResult;
        fn GetDecoderInfo(info: *mut *mut c_void) -> HResult;
        fn CopyPalette(palette: *const c_void) -> HResult;
        fn GetMetadataQueryReader(reader: *mut *mut c_void) -> HResult;
        fn GetPreview(preview: *mut *mut IWICBitmapSource) -> HResult;
        fn GetColorContexts(count: u32, contexts: *mut *mut c_void, actual: *mut u32) -> HResult;
        fn GetThumbnail(thumbnail: *mut *mut IWICBitmapSource) -> HResult;
        fn GetFrameCount(count: *mut u32) -> HResult;
        fn GetFrame(index: u32, frame: *mut *mut IWICBitmapFrameDecode) -> HResult;
    }
}

interface! {
    /// One picture that is written.
    IWICBitmapFrameEncode, IWICBitmapFrameEncodeVtable: IUnknown, 0x00000105_a8f2_4877_ba0a_fd2b6645fb94 {
        fn Initialize(options: *const c_void) -> HResult;
        fn SetSize(width: u32, height: u32) -> HResult;
        fn SetResolution(x: f64, y: f64) -> HResult;
        fn SetPixelFormat(format: *mut Guid) -> HResult;
        fn SetColorContexts(count: u32, contexts: *const *mut c_void) -> HResult;
        fn SetPalette(palette: *const c_void) -> HResult;
        fn SetThumbnail(thumbnail: *const IWICBitmapSource) -> HResult;
        fn WritePixels(lines: u32, stride: u32, size: u32, pixels: *const u8) -> HResult;
        fn WriteSource(source: *const IWICBitmapSource, part: *const c_void) -> HResult;
        fn Commit() -> HResult;
        fn GetMetadataQueryWriter(writer: *mut *mut c_void) -> HResult;
    }
}

interface! {
    /// A file that is written.
    IWICBitmapEncoder, IWICBitmapEncoderVtable: IUnknown, 0x00000103_a8f2_4877_ba0a_fd2b6645fb94 {
        fn Initialize(stream: *const IStream, options: u32) -> HResult;
        fn GetContainerFormat(format: *mut Guid) -> HResult;
        fn GetEncoderInfo(info: *mut *mut c_void) -> HResult;
        fn SetColorContexts(count: u32, contexts: *const *mut c_void) -> HResult;
        fn SetPalette(palette: *const c_void) -> HResult;
        fn SetThumbnail(thumbnail: *const IWICBitmapSource) -> HResult;
        fn SetPreview(preview: *const IWICBitmapSource) -> HResult;
        fn CreateNewFrame(frame: *mut *mut IWICBitmapFrameEncode, options: *mut *mut c_void) -> HResult;
        fn Commit() -> HResult;
        fn GetMetadataQueryWriter(writer: *mut *mut c_void) -> HResult;
    }
}

interface! {
    /// The pixels of another source at another size.
    IWICBitmapScaler, IWICBitmapScalerVtable: IWICBitmapSource, 0x00000302_a8f2_4877_ba0a_fd2b6645fb94 {
        fn Initialize(source: *const IWICBitmapSource, width: u32, height: u32, how: u32) -> HResult;
    }
}

interface! {
    /// Makes every other object here.
    IWICImagingFactory, IWICImagingFactoryVtable: IUnknown, 0xec5ec8a9_c395_4314_9c77_54d7a935ff70 {
        fn CreateDecoderFromFilename(
            name: *const u16, vendor: *const Guid, access: u32, options: u32, decoder: *mut *mut IWICBitmapDecoder,
        ) -> HResult;
        fn CreateDecoderFromStream(
            stream: *const IStream, vendor: *const Guid, options: u32, decoder: *mut *mut IWICBitmapDecoder,
        ) -> HResult;
        fn CreateDecoderFromFileHandle(
            file: usize, vendor: *const Guid, options: u32, decoder: *mut *mut IWICBitmapDecoder,
        ) -> HResult;
        fn CreateComponentInfo(class: *const Guid, info: *mut *mut c_void) -> HResult;
        fn CreateDecoder(format: *const Guid, vendor: *const Guid, decoder: *mut *mut IWICBitmapDecoder) -> HResult;
        fn CreateEncoder(format: *const Guid, vendor: *const Guid, encoder: *mut *mut IWICBitmapEncoder) -> HResult;
        fn CreatePalette(palette: *mut *mut c_void) -> HResult;
        fn CreateFormatConverter(converter: *mut *mut IWICFormatConverter) -> HResult;
        fn CreateBitmapScaler(scaler: *mut *mut IWICBitmapScaler) -> HResult;
        fn CreateBitmapClipper(clipper: *mut *mut c_void) -> HResult;
        fn CreateBitmapFlipRotator(rotator: *mut *mut c_void) -> HResult;
        fn CreateStream(stream: *mut *mut IWICStream) -> HResult;
        fn CreateColorContext(context: *mut *mut IWICColorContext) -> HResult;
        fn CreateColorTransformer(transform: *mut *mut IWICColorTransform) -> HResult;
        fn CreateBitmap(
            width: u32, height: u32, format: *const Guid, cache: u32, bitmap: *mut *mut IWICBitmap,
        ) -> HResult;
        fn CreateBitmapFromSource(
            source: *const IWICBitmapSource, cache: u32, bitmap: *mut *mut IWICBitmap,
        ) -> HResult;
        fn CreateBitmapFromSourceRect(
            source: *const IWICBitmapSource, x: u32, y: u32, width: u32, height: u32, bitmap: *mut *mut IWICBitmap,
        ) -> HResult;
        fn CreateBitmapFromMemory(
            width: u32, height: u32, format: *const Guid, stride: u32, size: u32, pixels: *const u8,
            bitmap: *mut *mut IWICBitmap,
        ) -> HResult;
        fn CreateBitmapFromHBITMAP(
            from: *const c_void, palette: *const c_void, alpha: u32, bitmap: *mut *mut IWICBitmap,
        ) -> HResult;
        fn CreateBitmapFromHICON(icon: *const c_void, bitmap: *mut *mut IWICBitmap) -> HResult;
        fn CreateComponentEnumerator(kinds: u32, options: u32, found: *mut *mut c_void) -> HResult;
        fn CreateFastMetadataEncoderFromDecoder(
            decoder: *const IWICBitmapDecoder, encoder: *mut *mut c_void,
        ) -> HResult;
        fn CreateFastMetadataEncoderFromFrameDecode(
            frame: *const IWICBitmapFrameDecode, encoder: *mut *mut c_void,
        ) -> HResult;
        fn CreateQueryWriter(format: *const Guid, vendor: *const Guid, writer: *mut *mut c_void) -> HResult;
        fn CreateQueryWriterFromReader(
            reader: *const c_void, vendor: *const Guid, writer: *mut *mut c_void,
        ) -> HResult;
    }
}

#[cfg(test)]
mod tests {
    use std::ptr;

    use super::*;

    #[test]
    fn a_picture_is_scaled_to_the_mean_of_its_pixels() {
        let black_and_white = [[0, 0, 0, 255], [255, 255, 255, 255]].concat();
        let (mut width, mut height, mut pixel) = (0, 0, [0u8; 4]);
        // SAFETY: each call writes an owned object, a size or as many bytes as it is told, and takes live objects.
        unsafe {
            let factory = factory().unwrap();
            let bitmap = Com::made("CreateBitmapFromMemory", |out| {
                factory.CreateBitmapFromMemory(2, 1, &PIXELS_PBGRA, 8, 8, black_and_white.as_ptr(), out)
            });
            let scaler = Com::made("CreateBitmapScaler", |out| factory.CreateBitmapScaler(out)).unwrap();
            scaler.Initialize(&**bitmap.unwrap(), 1, 1, SCALE_FANT).ok("IWICBitmapScaler::Initialize").unwrap();
            scaler.GetSize(&mut width, &mut height).ok("GetSize").unwrap();
            scaler.CopyPixels(ptr::null(), 4, 4, pixel.as_mut_ptr()).ok("CopyPixels").unwrap();
        }
        assert_eq!((width, height), (1, 1));
        assert!((126..=129).contains(&pixel[0]) && pixel[3] == 255, "{pixel:?}");
    }
}
