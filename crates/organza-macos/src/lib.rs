//! Organza on macOS: one AppKit window with a CAMetalLayer, frames paced by a
//! CADisplayLink that stops when nothing changes.
#![cfg(target_os = "macos")]
#![warn(missing_docs)]

mod access;
mod access_element;
mod alloc;
mod atlas;
mod bitmap;
mod clipboard;
mod coretext;
mod decode;
mod glass;
mod headless;
mod keys;
mod main_queue;
mod menu;
mod png;
#[doc(hidden)]
pub mod reference;
mod renderer;
mod view;

use std::path::Path;
use std::time::{Duration, Instant};

use objc2::runtime::ProtocolObject;
use objc2::{AllocAnyThread, MainThreadOnly};
use objc2_app_kit::{
    NSApplication, NSApplicationActivationPolicy, NSAutoresizingMaskOptions, NSBackingStoreType, NSColor, NSResponder,
    NSTrackingArea, NSTrackingAreaOptions, NSView, NSWindow, NSWindowStyleMask,
};
use objc2_core_foundation::CGSize;
use objc2_foundation::{MainThreadMarker, NSPoint, NSRect, NSSize, NSString};
use objc2_metal::MTLPixelFormat;
use objc2_quartz_core::CAMetalLayer;
use organza::{El, Size, Ui, div};

pub use alloc::PageAlloc;
pub use organza::{App, FrameInfo, WindowOptions};

pub use clipboard::SystemClipboard;
pub use coretext::CoreText;
pub use decode::{decode_image, encode_png, load_image};
pub use headless::Headless;
#[doc(hidden)]
pub use menu::build_bar;
pub use renderer::Renderer;
use view::{OrganzaView, State};

/// Runs `f` on the main thread with the window's Ui, and wakes the window so
/// the change is drawn. Callable from any thread. Calls from one thread run in
/// order. A call made before the window exists runs once it does, and a call
/// made after the window closed is dropped.
pub fn on_main(f: impl FnOnce(&mut Ui) + Send + 'static) {
    main_queue::push(Box::new(f));
}

/// Whether the system shows dark windows.
pub fn dark_appearance() -> bool {
    let Some(mtm) = MainThreadMarker::new() else { return false };
    let app = NSApplication::sharedApplication(mtm);
    let appearance = app.effectiveAppearance();
    appearance.name().to_string().contains("Dark")
}

/// Whether a window of this colour is dark, so that its glass is too.
fn is_dark(c: organza::Color) -> bool {
    0.2126 * c.r + 0.7152 * c.g + 0.0722 * c.b < 0.5
}

/// Opens the window and runs the application until it closes. `build`
/// receives the empty root (full window size) and returns the application.
/// Without a usable Metal device it prints the error to stderr and exits with
/// status 1.
pub fn run(options: WindowOptions, build: impl FnOnce(&mut Ui) -> Box<dyn App>) -> ! {
    let mtm = MainThreadMarker::new().expect("run on the main thread");
    let mut renderer = match Renderer::new() {
        Ok(renderer) => renderer,
        Err(err) => {
            eprintln!("organza: {err}");
            std::process::exit(1)
        }
    };
    renderer.set_clear(options.clear);
    let menus = options.menus;
    let app = NSApplication::sharedApplication(mtm);
    // Without activation the app stays out of the Dock and the menu bar.
    let policy = if options.activate {
        NSApplicationActivationPolicy::Regular
    } else {
        NSApplicationActivationPolicy::Accessory
    };
    app.setActivationPolicy(policy);
    if options.activate {
        menu::install(mtm, &app, &options.title, &menus);
    }
    let rect = NSRect::new(NSPoint::new(0., 0.), NSSize::new(options.width, options.height));
    let window = unsafe {
        NSWindow::initWithContentRect_styleMask_backing_defer(
            NSWindow::alloc(mtm),
            rect,
            NSWindowStyleMask::Titled
                | NSWindowStyleMask::Closable
                | NSWindowStyleMask::Miniaturizable
                | NSWindowStyleMask::Resizable,
            NSBackingStoreType::Buffered,
            false,
        )
    };
    unsafe { window.setReleasedWhenClosed(false) };
    window.setTitle(&NSString::from_str(&options.title));
    window.setAcceptsMouseMovedEvents(true);
    let view = OrganzaView::new(mtm, rect);
    // The page sits in a plain view, so that the system's glass can go under it.
    let content = NSView::initWithFrame(NSView::alloc(mtm), rect);
    view.setAutoresizingMask(
        NSAutoresizingMaskOptions::ViewWidthSizable | NSAutoresizingMaskOptions::ViewHeightSizable,
    );
    content.addSubview(&view);
    window.setContentView(Some(&content));
    let c = options.clear;
    window.setBackgroundColor(Some(&NSColor::colorWithSRGBRed_green_blue_alpha(
        c.r.into(),
        c.g.into(),
        c.b.into(),
        c.a.into(),
    )));
    let responder: &NSResponder = &view;
    window.makeFirstResponder(Some(responder));
    let area = unsafe {
        NSTrackingArea::initWithRect_options_owner_userInfo(
            NSTrackingArea::alloc(),
            rect,
            NSTrackingAreaOptions::MouseEnteredAndExited
                | NSTrackingAreaOptions::ActiveAlways
                | NSTrackingAreaOptions::InVisibleRect,
            Some(&view),
            None,
        )
    };
    view.addTrackingArea(&area);
    window.setDelegate(Some(ProtocolObject::from_ref(&*view)));
    app.setDelegate(Some(ProtocolObject::from_ref(&*view)));
    window.center();
    let scale = window.backingScaleFactor();

    let layer = CAMetalLayer::new();
    layer.setDevice(Some(renderer.device()));
    layer.setPixelFormat(MTLPixelFormat::BGRA8Unorm);
    layer.setFramebufferOnly(true);
    layer.setOpaque(true);
    layer.setContentsScale(scale);
    layer.setDrawableSize(CGSize { width: options.width * scale, height: options.height * scale });
    view.setLayer(Some(&layer));
    view.setWantsLayer(true);

    let text = CoreText::new(&renderer);
    let root: El = div().size_full();
    let mut ui =
        Ui::new(Box::new(text), Size { w: options.width as f32, h: options.height as f32 }, scale as f32, root);
    ui.set_clipboard(Box::new(SystemClipboard::general()));
    ui.set_native_glass(true);
    let application = build(&mut ui);
    OrganzaView::start(
        &view,
        State::new(ui, application, renderer, layer, menus).with_dark_glass(is_dark(c)),
        options.max_fps,
    );

    if options.activate {
        window.makeKeyAndOrderFront(None);
        app.activate();
    } else {
        // Shown in front of the other apps' windows, but never key: the keyboard stays where it was.
        window.orderFrontRegardless();
    }
    app.run();
    std::process::exit(0)
}

/// The time of frame `frame` (from 1) in a capture that starts at `start`:
/// frames run at 60 Hz, so a shot is the same on every run.
fn frame_time(start: Instant, frame: u64) -> Instant {
    start + Duration::from_secs_f64(frame as f64 / 60.)
}

/// Runs `frames` application frames without a window, draws the last one
/// at `scale` and writes it to `path` as a PNG. `build` is as in [`run`].
/// An error when the Mac has no usable Metal device, as [`Headless::new`].
pub fn snapshot(
    options: &WindowOptions,
    scale: f64,
    frames: u64,
    path: &Path,
    build: impl FnOnce(&mut Ui) -> Box<dyn App>,
) -> std::io::Result<()> {
    let mut headless = Headless::new(options, scale, build)?;
    for _ in 0..frames {
        headless.frame();
    }
    headless.save(path)
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use super::frame_time;

    #[test]
    fn frame_i_is_at_start_plus_i_sixtieths_of_a_second() {
        let start = Instant::now();
        assert_eq!(frame_time(start, 1), start + Duration::from_secs_f64(1. / 60.));
        assert_eq!(frame_time(start, 60), start + Duration::from_secs(1));
    }
}
