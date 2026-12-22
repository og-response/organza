//! The system's imaging, WIC: decodes a picture, converts its pixels and scales it.
//!
//! Its library is opened when the first picture is, so that a program without one does not have it in memory. A
//! pointer to an object that Organza never asks for is a pointer to an [`IUnknown`].

use std::ffi::{CStr, c_void};

use super::com::{Com, Failed, Guid, HResult, IUnknown, interface};
use super::dwrite::Bool;

/// `WINCODEC_SDK_VERSION`: the version of the interfaces, as Windows 8 and later have them.
const VERSION: u32 = 0x0237;
/// `LOAD_LIBRARY_SEARCH_SYSTEM32`: the library is the system's own.
const SEARCH_SYSTEM32: u32 = 0x800;
/// `GUID_WICPixelFormat32bppPBGRA`: a byte each of blue, green, red and alpha, the colours multiplied by the alpha. A
/// scaled picture is in this order whatever the order of its source.
pub const FORMAT_BGRA_PREMULTIPLIED: Guid = Guid::new(0x6fddc324_4e03_4bfe_b185_3d77768dc910);
/// `WICDecodeMetadataCacheOnDemand`.
pub const DECODE_ON_DEMAND: i32 = 0;
/// `WICBitmapDitherTypeNone`.
pub const DITHER_NONE: i32 = 0;
/// `WICBitmapPaletteTypeCustom`: the picture has no palette.
pub const PALETTE_CUSTOM: i32 = 0;
/// `WICBitmapInterpolationModeFant`: a pixel is the mean of those it stands for.
pub const INTERPOLATION_FANT: i32 = 3;

#[link(name = "kernel32", kind = "raw-dylib")]
unsafe extern "system" {
    fn LoadLibraryExW(name: *const u16, file: *mut c_void, flags: u32) -> *mut c_void;
    fn GetProcAddress(library: *mut c_void, name: *const std::ffi::c_char) -> *mut c_void;
}

/// Makes the objects of WIC. The library stays open, as the system's libraries do.
pub fn factory() -> Result<Com<IWICImagingFactory>, Failed> {
    const NAME: &CStr = c"WICCreateImagingFactory_Proxy";
    let missing = Failed { what: "WICCreateImagingFactory_Proxy", code: HResult::NO_INTERFACE };
    let library: Vec<u16> = "windowscodecs.dll\0".encode_utf16().collect();
    // SAFETY: both names end with a zero. The function of that name takes a version and a place for an owned factory,
    // and needs no COM on the thread.
    unsafe {
        let library = LoadLibraryExW(library.as_ptr(), std::ptr::null_mut(), SEARCH_SYSTEM32);
        if library.is_null() {
            return Err(missing);
        }
        let function = GetProcAddress(library, NAME.as_ptr());
        if function.is_null() {
            return Err(missing);
        }
        let create: unsafe extern "system" fn(u32, *mut *mut IWICImagingFactory) -> HResult =
            std::mem::transmute(function);
        Com::made("WICCreateImagingFactory_Proxy", |out| create(VERSION, out))
    }
}

interface! {
    /// Makes every other object of WIC.
    IWICImagingFactory, IWICImagingFactoryVtable: IUnknown, 0xec5ec8a9_c395_4314_9c77_54d7a935ff70 {
        fn CreateDecoderFromFilename(
            filename: *const u16, vendor: *const Guid, desired_access: u32, options: i32,
            decoder: *mut *mut IWICBitmapDecoder,
        ) -> HResult;
        fn CreateDecoderFromStream(
            stream: *mut IUnknown, vendor: *const Guid, options: i32, decoder: *mut *mut IWICBitmapDecoder,
        ) -> HResult;
        fn CreateDecoderFromFileHandle(
            file: usize, vendor: *const Guid, options: i32, decoder: *mut *mut IWICBitmapDecoder,
        ) -> HResult;
        fn CreateComponentInfo(component: *const Guid, info: *mut *mut IUnknown) -> HResult;
        fn CreateDecoder(
            container_format: *const Guid, vendor: *const Guid, decoder: *mut *mut IWICBitmapDecoder,
        ) -> HResult;
        fn CreateEncoder(
            container_format: *const Guid, vendor: *const Guid, encoder: *mut *mut IUnknown,
        ) -> HResult;
        fn CreatePalette(palette: *mut *mut IUnknown) -> HResult;
        fn CreateFormatConverter(format_converter: *mut *mut IWICFormatConverter) -> HResult;
        fn CreateBitmapScaler(bitmap_scaler: *mut *mut IWICBitmapScaler) -> HResult;
        fn CreateBitmapClipper(bitmap_clipper: *mut *mut IUnknown) -> HResult;
        fn CreateBitmapFlipRotator(bitmap_flip_rotator: *mut *mut IUnknown) -> HResult;
        fn CreateStream(stream: *mut *mut IWICStream) -> HResult;
        fn CreateColorContext(color_context: *mut *mut IUnknown) -> HResult;
        fn CreateColorTransformer(color_transform: *mut *mut IUnknown) -> HResult;
        fn CreateBitmap(
            width: u32, height: u32, pixel_format: *const Guid, option: i32, bitmap: *mut *mut IUnknown,
        ) -> HResult;
        fn CreateBitmapFromSource(
            bitmap_source: *mut IWICBitmapSource, option: i32, bitmap: *mut *mut IUnknown,
        ) -> HResult;
        fn CreateBitmapFromSourceRect(
            bitmap_source: *mut IWICBitmapSource, x: u32, y: u32, width: u32, height: u32,
            bitmap: *mut *mut IUnknown,
        ) -> HResult;
        fn CreateBitmapFromMemory(
            width: u32, height: u32, pixel_format: *const Guid, stride: u32, buffer_size: u32,
            buffer: *const u8, bitmap: *mut *mut IUnknown,
        ) -> HResult;
        fn CreateBitmapFromHBITMAP(
            bitmap_handle: *mut c_void, palette: *mut c_void, options: i32, bitmap: *mut *mut IUnknown,
        ) -> HResult;
        fn CreateBitmapFromHICON(icon: *mut c_void, bitmap: *mut *mut IUnknown) -> HResult;
        fn CreateComponentEnumerator(
            component_types: u32, options: u32, enumerator: *mut *mut IUnknown,
        ) -> HResult;
        fn CreateFastMetadataEncoderFromDecoder(
            decoder: *mut IWICBitmapDecoder, fast_encoder: *mut *mut IUnknown,
        ) -> HResult;
        fn CreateFastMetadataEncoderFromFrameDecode(
            frame_decoder: *mut IWICBitmapFrameDecode, fast_encoder: *mut *mut IUnknown,
        ) -> HResult;
        fn CreateQueryWriter(
            metadata_format: *const Guid, vendor: *const Guid, query_writer: *mut *mut IUnknown,
        ) -> HResult;
        fn CreateQueryWriterFromReader(
            query_reader: *mut IUnknown, vendor: *const Guid, query_writer: *mut *mut IUnknown,
        ) -> HResult;
    }
}

interface! {
    /// Something with pixels to copy.
    IWICBitmapSource, IWICBitmapSourceVtable: IUnknown, 0x00000120_a8f2_4877_ba0a_fd2b6645fb94 {
        fn GetSize(width: *mut u32, height: *mut u32) -> HResult;
        fn GetPixelFormat(pixel_format: *mut Guid) -> HResult;
        fn GetResolution(dpi_x: *mut f64, dpi_y: *mut f64) -> HResult;
        fn CopyPalette(palette: *mut IUnknown) -> HResult;
        fn CopyPixels(rect: *const c_void, stride: u32, buffer_size: u32, buffer: *mut u8) -> HResult;
    }
}

interface! {
    /// The pictures of a file.
    IWICBitmapDecoder, IWICBitmapDecoderVtable: IUnknown, 0x9edde9e7_8dee_47ea_99df_e6faf2ed44bf {
        fn QueryCapability(stream: *mut IUnknown, capability: *mut u32) -> HResult;
        fn Initialize(stream: *mut IUnknown, cache_options: i32) -> HResult;
        fn GetContainerFormat(container_format: *mut Guid) -> HResult;
        fn GetDecoderInfo(decoder_info: *mut *mut IUnknown) -> HResult;
        fn CopyPalette(palette: *mut IUnknown) -> HResult;
        fn GetMetadataQueryReader(metadata_query_reader: *mut *mut IUnknown) -> HResult;
        fn GetPreview(bitmap_source: *mut *mut IWICBitmapSource) -> HResult;
        fn GetColorContexts(count: u32, color_contexts: *mut *mut IUnknown, actual_count: *mut u32) -> HResult;
        fn GetThumbnail(thumbnail: *mut *mut IWICBitmapSource) -> HResult;
        fn GetFrameCount(count: *mut u32) -> HResult;
        fn GetFrame(index: u32, bitmap_frame: *mut *mut IWICBitmapFrameDecode) -> HResult;
    }
}

interface! {
    /// One picture of a file.
    IWICBitmapFrameDecode, IWICBitmapFrameDecodeVtable: IWICBitmapSource, 0x3b16811b_6a43_4ec9_a813_3d930c13b940 {
        fn GetMetadataQueryReader(metadata_query_reader: *mut *mut IUnknown) -> HResult;
        fn GetColorContexts(count: u32, color_contexts: *mut *mut IUnknown, actual_count: *mut u32) -> HResult;
        fn GetThumbnail(thumbnail: *mut *mut IWICBitmapSource) -> HResult;
    }
}

interface! {
    /// A picture in another format of pixels.
    IWICFormatConverter, IWICFormatConverterVtable: IWICBitmapSource, 0x00000301_a8f2_4877_ba0a_fd2b6645fb94 {
        fn Initialize(
            source: *mut IWICBitmapSource, format: *const Guid, dither: i32, palette: *mut IUnknown,
            alpha_threshold_percent: f64, palette_translate: i32,
        ) -> HResult;
        fn CanConvert(source_format: *const Guid, destination_format: *const Guid, can: *mut Bool) -> HResult;
    }
}

interface! {
    /// A picture at another size.
    IWICBitmapScaler, IWICBitmapScalerVtable: IWICBitmapSource, 0x00000302_a8f2_4877_ba0a_fd2b6645fb94 {
        fn Initialize(source: *mut IWICBitmapSource, width: u32, height: u32, mode: i32) -> HResult;
    }
}

interface! {
    /// Bytes read or written one after another.
    ISequentialStream, ISequentialStreamVtable: IUnknown, 0x0c733a30_2a1c_11ce_ade5_00aa0044773d {
        fn Read(buffer: *mut c_void, size: u32, read: *mut u32) -> HResult;
        fn Write(buffer: *const c_void, size: u32, written: *mut u32) -> HResult;
    }
}

interface! {
    /// Bytes with a place in them that moves.
    IStream, IStreamVtable: ISequentialStream, 0x0000000c_0000_0000_c000_000000000046 {
        fn Seek(by: i64, origin: u32, place: *mut u64) -> HResult;
        fn SetSize(size: u64) -> HResult;
        fn CopyTo(stream: *mut IStream, size: u64, read: *mut u64, written: *mut u64) -> HResult;
        fn Commit(flags: u32) -> HResult;
        fn Revert() -> HResult;
        fn LockRegion(offset: u64, size: u64, kind: u32) -> HResult;
        fn UnlockRegion(offset: u64, size: u64, kind: u32) -> HResult;
        fn Stat(stat: *mut c_void, flags: u32) -> HResult;
        fn Clone(stream: *mut *mut IStream) -> HResult;
    }
}

interface! {
    /// A stream of bytes in memory.
    IWICStream, IWICStreamVtable: IStream, 0x135ff860_22b7_4ddf_b0f6_218f4f299a43 {
        fn InitializeFromIStream(stream: *mut IStream) -> HResult;
        fn InitializeFromFilename(file_name: *const u16, desired_access: u32) -> HResult;
        fn InitializeFromMemory(buffer: *const u8, buffer_size: u32) -> HResult;
        fn InitializeFromIStreamRegion(stream: *mut IStream, offset: u64, max_size: u64) -> HResult;
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use std::ptr;

    use super::*;

    /// A PNG of `width` by `height` pixels of four bytes each: RGBA, not multiplied by the alpha.
    pub fn png(width: u32, height: u32, pixels: &[u8]) -> Vec<u8> {
        let crc = |bytes: &[u8]| {
            !bytes.iter().fold(!0u32, |crc, &byte| {
                (0..8).fold(crc ^ u32::from(byte), |crc, _| (crc >> 1) ^ (0xEDB8_8320 & (crc & 1).wrapping_neg()))
            })
        };
        let mut file = b"\x89PNG\r\n\x1a\n".to_vec();
        let mut chunk = |name: &[u8; 4], data: &[u8]| {
            let named = [name, data].concat();
            file.extend((data.len() as u32).to_be_bytes());
            file.extend(&named);
            file.extend(crc(&named).to_be_bytes());
        };
        chunk(b"IHDR", &[&width.to_be_bytes()[..], &height.to_be_bytes(), &[8, 6, 0, 0, 0]].concat());
        // Each row starts with the number of its filter, and all of them are one block that is not compressed.
        let rows: Vec<u8> = pixels.chunks(4 * width as usize).flat_map(|row| [&[0], row].concat()).collect();
        let length = u16::try_from(rows.len()).expect("a small picture");
        let (mut a, mut b) = (1, 0);
        for &byte in &rows {
            a = (a + u32::from(byte)) % 65521;
            b = (b + a) % 65521;
        }
        let head = [&[0x78, 0x01, 0x01][..], &length.to_le_bytes(), &(!length).to_le_bytes()].concat();
        chunk(b"IDAT", &[&head[..], &rows, &(b << 16 | a).to_be_bytes()].concat());
        chunk(b"IEND", &[]);
        file
    }

    /// Calls the running system through every interface above: a method is found by its place.
    #[test]
    fn a_picture_is_read_through_every_object() {
        let bytes = png(2, 1, &[255, 0, 0, 255, 0, 0, 255, 128]);
        let factory = factory().expect("the imaging of the system");
        let (mut read, mut place, mut first) = (0, 0, [0u8; 4]);
        let (mut width, mut height, mut frames, mut can) = (0, 0, 0, 0);
        let mut pixels = [0; 8];
        // SAFETY: each call writes an owned object, a value or as many bytes as it is told, and takes objects that
        // are alive. The bytes of the file live through all of them.
        unsafe {
            let stream = Com::made("CreateStream", |out| factory.CreateStream(out)).unwrap();
            stream.InitializeFromMemory(bytes.as_ptr(), bytes.len() as u32).ok("InitializeFromMemory").unwrap();
            stream.Read(first.as_mut_ptr().cast(), 4, &mut read).ok("Read").unwrap();
            assert_eq!((&first, read), (b"\x89PNG", 4));
            stream.Seek(0, 0, &mut place).ok("Seek").unwrap();
            let decoder = Com::made("CreateDecoderFromStream", |out| {
                factory.CreateDecoderFromStream(stream.as_ptr().cast(), ptr::null(), DECODE_ON_DEMAND, out)
            });
            let decoder = decoder.unwrap();
            decoder.GetFrameCount(&mut frames).ok("GetFrameCount").unwrap();
            let frame = Com::made("GetFrame", |out| decoder.GetFrame(0, out)).unwrap();
            frame.GetSize(&mut width, &mut height).ok("GetSize").unwrap();
            assert_eq!((frames, width, height), (1, 2, 1));
            let mut format = Guid::new(0);
            frame.GetPixelFormat(&mut format).ok("GetPixelFormat").unwrap();
            let converter = Com::made("CreateFormatConverter", |out| factory.CreateFormatConverter(out)).unwrap();
            converter.CanConvert(&format, &FORMAT_BGRA_PREMULTIPLIED, &mut can).ok("CanConvert").unwrap();
            assert_ne!(can, 0);
            converter
                .Initialize(
                    frame.as_ptr().cast(),
                    &FORMAT_BGRA_PREMULTIPLIED,
                    DITHER_NONE,
                    ptr::null_mut(),
                    0.,
                    PALETTE_CUSTOM,
                )
                .ok("IWICFormatConverter::Initialize")
                .unwrap();
            let scaler = Com::made("CreateBitmapScaler", |out| factory.CreateBitmapScaler(out)).unwrap();
            scaler
                .Initialize(converter.as_ptr().cast(), 2, 1, INTERPOLATION_FANT)
                .ok("IWICBitmapScaler::Initialize")
                .unwrap();
            scaler.CopyPixels(ptr::null(), 8, 8, pixels.as_mut_ptr()).ok("CopyPixels").unwrap();
            // The last method of the factory refuses a reader that is none.
            let mut writer = ptr::null_mut();
            assert!(factory.CreateQueryWriterFromReader(ptr::null_mut(), ptr::null(), &mut writer).ok("none").is_err());
        }
        assert_eq!(pixels, [0, 0, 255, 255, 128, 0, 0, 128], "the blue pixel is multiplied by its alpha");
    }
}
