//! Core Graphics: bitmap contexts, the drawing that Organza asks of them, and images.

use std::ffi::c_void;

use super::core_foundation::cf_types;
use super::geometry::{CGFloat, CGRect, constants};
use super::message::{Argument, Encode, Reply};
use super::rc::Retained;

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C-unwind" {
    fn CGColorSpaceCreateDeviceGray() -> *const CGColorSpace;
    fn CGColorSpaceCreateDeviceRGB() -> *const CGColorSpace;

    fn CGBitmapContextCreate(
        data: *mut c_void,
        width: usize,
        height: usize,
        bits_per_component: usize,
        bytes_per_row: usize,
        space: *const CGColorSpace,
        bitmap_info: u32,
    ) -> *const CGContext;
    fn CGBitmapContextCreateImage(context: *const CGContext) -> *const CGImage;

    fn CGImageGetWidth(image: *const CGImage) -> usize;
    fn CGImageGetHeight(image: *const CGImage) -> usize;

    fn CGContextScaleCTM(context: *const CGContext, x: CGFloat, y: CGFloat);
    fn CGContextSetAllowsAntialiasing(context: *const CGContext, on: bool);
    fn CGContextSetShouldAntialias(context: *const CGContext, on: bool);
    fn CGContextSetAllowsFontSubpixelPositioning(context: *const CGContext, on: bool);
    fn CGContextSetShouldSubpixelPositionFonts(context: *const CGContext, on: bool);
    fn CGContextSetAllowsFontSubpixelQuantization(context: *const CGContext, on: bool);
    fn CGContextSetShouldSubpixelQuantizeFonts(context: *const CGContext, on: bool);
    fn CGContextSetShouldSmoothFonts(context: *const CGContext, on: bool);
    fn CGContextSetGrayFillColor(context: *const CGContext, gray: CGFloat, alpha: CGFloat);
    fn CGContextSetInterpolationQuality(context: *const CGContext, quality: CGInterpolationQuality);
    fn CGContextDrawImage(context: *const CGContext, rect: CGRect, image: *const CGImage);

    fn CGContextSetLineWidth(context: *const CGContext, width: CGFloat);
    fn CGContextSetLineCap(context: *const CGContext, cap: CGLineCap);
    fn CGContextSetLineJoin(context: *const CGContext, join: CGLineJoin);
    fn CGContextMoveToPoint(context: *const CGContext, x: CGFloat, y: CGFloat);
    fn CGContextAddLineToPoint(context: *const CGContext, x: CGFloat, y: CGFloat);
    fn CGContextAddCurveToPoint(
        context: *const CGContext,
        x1: CGFloat,
        y1: CGFloat,
        x2: CGFloat,
        y2: CGFloat,
        x: CGFloat,
        y: CGFloat,
    );
    fn CGContextClosePath(context: *const CGContext);
    fn CGContextDrawPath(context: *const CGContext, mode: CGPathDrawingMode);
}

constants! {
    /// The numbers of `CGImage.h`, `CGContext.h` and `CGPath.h`.
    const GRAPHICS_CONSTANTS;

    /// Where the alpha of a pixel is.
    CGImageAlphaInfo(u32 = "I") "kCGImageAlpha" { PremultipliedLast = 1, PremultipliedFirst = 2, NoneSkipFirst = 6, Only = 7 }
    /// The order of the bytes of a pixel.
    CGImageByteOrder(u32 = "I") "kCGImageByte" { Order32Little = 2 << 12, Order32Big = 4 << 12 }
    /// How the pixels of an image are mixed when it is drawn at another size.
    CGInterpolationQuality(i32 = "i") "kCGInterpolation" { High = 3 }
    /// How a line ends.
    CGLineCap(i32 = "i") "kCGLineCap" { Round = 1 }
    /// How two lines meet.
    CGLineJoin(i32 = "i") "kCGLineJoin" { Round = 1 }
    /// What is drawn of a path.
    CGPathDrawingMode(i32 = "i") "kCGPath" { Fill = 0, EOFill = 1, Stroke = 2, FillStroke = 3, EOFillStroke = 4 }
}

cf_types! {
    /// What the numbers of a colour mean.
    CGColorSpace;
    /// Something to draw into.
    CGContext;
    /// A picture.
    CGImage;
}

// SAFETY: a `CGImageRef` is a pointer to a struct that only Core Graphics knows.
unsafe impl Encode for *const CGImage {
    const CODE: &'static str = "^{CGImage=}";
}

// SAFETY: the reference keeps the image alive for the call.
unsafe impl Argument for &CGImage {
    type Raw = *const CGImage;
    fn raw(self) -> *const CGImage {
        self
    }
}

// SAFETY: no method that creates or copies answers with an image here, so the image is
// another's, and is retained.
unsafe impl Reply for Option<Retained<CGImage>> {
    type Raw = *const CGImage;
    unsafe fn take(raw: *const CGImage, owned: bool) -> Self {
        // SAFETY: the method's answer is null or an image, owned or not as the caller says.
        unsafe { if owned { Retained::from_owned(raw) } else { Retained::from_borrowed(raw) } }
    }
}

impl CGColorSpace {
    /// The screen's own greys.
    pub fn device_gray() -> Option<Retained<CGColorSpace>> {
        // SAFETY: the answer is owned.
        unsafe { Retained::from_owned(CGColorSpaceCreateDeviceGray()) }
    }

    /// The screen's own colours.
    pub fn device_rgb() -> Option<Retained<CGColorSpace>> {
        // SAFETY: the answer is owned.
        unsafe { Retained::from_owned(CGColorSpaceCreateDeviceRGB()) }
    }
}

impl CGImage {
    pub fn width(&self) -> usize {
        // SAFETY: the image is live.
        unsafe { CGImageGetWidth(self) }
    }

    pub fn height(&self) -> usize {
        // SAFETY: the image is live.
        unsafe { CGImageGetHeight(self) }
    }
}

/// The drawing calls: each takes a live context and numbers, so each is safe.
macro_rules! context_calls {
    ($( $(#[$doc:meta])* $name:ident = $function:ident($($arg:ident: $ty:ty),*); )*) => {
        impl CGContext { $(
            $(#[$doc])*
            pub fn $name(&self $(, $arg: $ty)*) {
                // SAFETY: the context is live, and the function takes any numbers.
                unsafe { $function(self $(, $arg)*) }
            }
        )* }
    };
}

context_calls! {
    /// Scales everything that is drawn from here.
    scale = CGContextScaleCTM(x: CGFloat, y: CGFloat);
    set_allows_antialiasing = CGContextSetAllowsAntialiasing(on: bool);
    set_should_antialias = CGContextSetShouldAntialias(on: bool);
    set_allows_font_subpixel_positioning = CGContextSetAllowsFontSubpixelPositioning(on: bool);
    set_should_subpixel_position_fonts = CGContextSetShouldSubpixelPositionFonts(on: bool);
    set_allows_font_subpixel_quantization = CGContextSetAllowsFontSubpixelQuantization(on: bool);
    set_should_subpixel_quantize_fonts = CGContextSetShouldSubpixelQuantizeFonts(on: bool);
    set_should_smooth_fonts = CGContextSetShouldSmoothFonts(on: bool);
    set_gray_fill = CGContextSetGrayFillColor(gray: CGFloat, alpha: CGFloat);
    set_interpolation_quality = CGContextSetInterpolationQuality(quality: CGInterpolationQuality);
    set_line_width = CGContextSetLineWidth(width: CGFloat);
    set_line_cap = CGContextSetLineCap(cap: CGLineCap);
    set_line_join = CGContextSetLineJoin(join: CGLineJoin);
    move_to = CGContextMoveToPoint(x: CGFloat, y: CGFloat);
    line_to = CGContextAddLineToPoint(x: CGFloat, y: CGFloat);
    curve_to = CGContextAddCurveToPoint(x1: CGFloat, y1: CGFloat, x2: CGFloat, y2: CGFloat, x: CGFloat, y: CGFloat);
    close_path = CGContextClosePath();
    draw_path = CGContextDrawPath(mode: CGPathDrawingMode);
}

impl CGContext {
    /// A context that draws into `data`, rows from the top. `None` when Core
    /// Graphics has no such format.
    ///
    /// # Safety
    ///
    /// `data` points to `bytes_per_row * height` bytes, which nothing else uses
    /// while the context lives.
    pub unsafe fn bitmap(
        data: *mut u8,
        width: usize,
        height: usize,
        bytes_per_row: usize,
        space: &CGColorSpace,
        bitmap_info: u32,
    ) -> Option<Retained<CGContext>> {
        // SAFETY: the caller gives the memory. The answer is owned.
        unsafe {
            Retained::from_owned(CGBitmapContextCreate(
                data.cast(),
                width,
                height,
                8,
                bytes_per_row,
                space,
                bitmap_info,
            ))
        }
    }

    /// A copy of the pixels of a bitmap context. `None` for any other context.
    pub fn image(&self) -> Option<Retained<CGImage>> {
        // SAFETY: the context is live. The answer is owned.
        unsafe { Retained::from_owned(CGBitmapContextCreateImage(self)) }
    }

    /// Draws `image` into `rect`.
    pub fn draw_image(&self, rect: CGRect, image: &CGImage) {
        // SAFETY: the context and the image are live.
        unsafe { CGContextDrawImage(self, rect, image) }
    }
}
