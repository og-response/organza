//! QuartzCore: the layer that Metal draws into, and the display link that asks
//! for a frame.

use super::foundation::{NSObject, NSRunLoop, NSString};
use super::geometry::{CAFrameRateRange, CGFloat, CGSize};
use super::messages;
use super::metal::{MTLDevice, MTLDrawable, MTLPixelFormat, MTLTexture};
use super::rc::Retained;
use super::runtime::{Object, object_types};

#[link(name = "QuartzCore", kind = "framework")]
unsafe extern "C" {}

object_types! {
    /// A layer of a view or a window.
    class CALayer: NSObject = "OBJC_CLASS_$_CALayer";
    /// A layer whose pixels come from Metal: the object of QuartzCore's class.
    ///
    /// A layer that other code made comes in by its pointer, through
    /// [`Retained::from_borrowed`], and [`Retained::as_ptr`] gives the pointer out.
    class CAMetalLayer: CALayer = "OBJC_CLASS_$_CAMetalLayer";
    /// Calls a method for each frame of a display.
    class CADisplayLink: NSObject = "OBJC_CLASS_$_CADisplayLink";
}

object_types! {
    /// Calls a method for each frame of a [`CAMetalLayer`], with the texture to draw it into. macOS 14 and newer have it.
    newer class CAMetalDisplayLink: NSObject = c"CAMetalDisplayLink";
    /// One call of a [`CAMetalDisplayLink`].
    newer class CAMetalDisplayLinkUpdate: NSObject = c"CAMetalDisplayLinkUpdate";
}

object_types! {
    /// One texture of a [`CAMetalLayer`], to draw into and then show.
    protocol CAMetalDrawable: MTLDrawable;
}

messages! {
    const QUARTZ;

    impl CALayer {
        /// The pixels for each point.
        call set_contents_scale(scale: CGFloat) = "setContentsScale:";
        /// How round the corners are.
        call set_corner_radius(radius: CGFloat) = "setCornerRadius:";
        /// Whether what is outside the layer's shape is cut off.
        call set_masks_to_bounds(masks: bool) = "setMasksToBounds:";
        /// Says that every pixel is opaque.
        call set_opaque(opaque: bool) = "setOpaque:";
    }

    impl CAMetalLayer {
        /// A layer with no device yet.
        init new() -> Retained<CAMetalLayer> = "init";
        /// The device that makes the layer's textures.
        call set_device(device: Option<&MTLDevice>) = "setDevice:";
        /// The format of the layer's textures.
        call set_pixel_format(format: MTLPixelFormat) = "setPixelFormat:";
        /// Says that the textures are only drawn into, and never read.
        call set_framebuffer_only(only: bool) = "setFramebufferOnly:";
        /// The size of the layer's textures in pixels.
        call set_drawable_size(size: CGSize) = "setDrawableSize:";
        /// The next texture to draw into. This waits until the display gives one
        /// back, and answers `None` when that takes too long.
        call next_drawable() -> Option<Retained<CAMetalDrawable>> = "nextDrawable";
    }

    impl CAMetalDrawable {
        /// The texture to draw into.
        call texture() -> Retained<MTLTexture> = "texture";
    }

    impl CADisplayLink {
        /// Whether the link calls no one for now.
        call set_paused(paused: bool) = "setPaused:";
        /// The frame rates the link may run at.
        call set_preferred_rate(range: CAFrameRateRange) = "setPreferredFrameRateRange:";
        /// Starts the calls, from `run_loop` while it runs in `mode`.
        call add_to(run_loop: &NSRunLoop, mode: &NSString) = "addToRunLoop:forMode:";
        /// Ends the calls and lets go of the target.
        call invalidate() = "invalidate";
    }

    impl CAMetalDisplayLink {
        /// A link for the frames of `layer`. While it exists, asking the layer itself for a texture throws.
        init for_layer(layer: &CAMetalLayer) -> Retained<CAMetalDisplayLink> = "initWithMetalLayer:";
        /// The object that is called, which the link does not keep.
        ///
        /// # Safety
        ///
        /// The object has the method `metalDisplayLink:needsUpdate:`.
        unsafe_call set_delegate(delegate: Option<&Object>) = "setDelegate:";
        /// The frame rates the link may run at.
        call set_preferred_rate(range: CAFrameRateRange) = "setPreferredFrameRateRange:";
        /// How many frames before it is shown a texture is given out.
        call set_preferred_latency(frames: f32) = "setPreferredFrameLatency:";
        /// Starts the calls, from `run_loop` while it runs in `mode`.
        call add_to(run_loop: &NSRunLoop, mode: &NSString) = "addToRunLoop:forMode:";
        /// Ends the calls. The layer gives out textures itself again.
        call invalidate() = "invalidate";
    }

    impl CAMetalDisplayLinkUpdate {
        /// The texture for this frame.
        call drawable() -> Retained<CAMetalDrawable> = "drawable";
    }
}
