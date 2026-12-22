//! Organza on macOS: one AppKit window with a CAMetalLayer, frames paced by a
//! CADisplayLink that stops when nothing changes.
#![cfg(target_os = "macos")]
#![warn(missing_docs)]

mod access_element;
mod access_text;
mod alloc;
mod atlas;
mod bitmap;
mod clipboard;
mod coretext;
mod decode;
mod file_dialog;
mod glass;
mod headless;
mod keys;
mod line_text;
mod main_queue;
mod menu;
mod png;
#[doc(hidden)]
pub mod reference;
mod renderer;
mod simple_shaper;
#[doc(hidden)]
pub mod sys;
mod view;

use std::io;
use std::path::Path;
use std::time::{Duration, Instant};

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
use sys::MainThreadMarker;
pub use sys::Retained;
use sys::appkit::{
    NSApplication, NSApplicationActivationPolicy, NSAutoresizingMaskOptions, NSBackingStoreType, NSColor, NSScreen,
    NSTrackingArea, NSTrackingAreaOptions, NSView, NSWindow, NSWindowButton, NSWindowStyleMask,
    NSWindowTitleVisibility,
};
use sys::foundation::NSString;
use sys::geometry::{CGRect, CGSize};
pub use sys::metal::MTLDevice;
use sys::metal::MTLPixelFormat;
pub use sys::quartz::CAMetalLayer;
use sys::runtime::ObjectType;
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
    let app = NSApplication::shared(mtm);
    let appearance = app.appearance();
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
///
/// A panic in the application, in a frame or in a handler of an event, prints
/// its message and aborts the process. It does not unwind out of this function:
/// the system's event loop is between the two, and a panic must not pass it.
pub fn run(options: WindowOptions, build: impl FnOnce(&mut Ui) -> Box<dyn App>) -> ! {
    let mtm = MainThreadMarker::new().expect("run on the main thread");
    let _window = match open(options, build) {
        Ok(window) => window,
        Err(err) => {
            eprintln!("organza: {err}");
            std::process::exit(1)
        }
    };
    NSApplication::shared(mtm).run();
    std::process::exit(0)
}

/// The points that a window leaves free on a screen that has room for it.
const SPARE: f64 = 40.;

/// Whether a window of this size in points fits on the main screen, beside the menu bar and the Dock.
fn has_room(mtm: MainThreadMarker, window: CGSize) -> bool {
    let Some(screen) = NSScreen::main(mtm) else { return true };
    let free = screen.visible_frame().size;
    window.width + SPARE <= free.width && window.height + SPARE <= free.height
}

/// Gives the page the place of the title bar and its buttons. The window keeps its shadow, its round corners and the
/// edges that resize it.
fn take_title_bar(window: &NSWindow) {
    window.set_titlebar_transparent(true);
    window.set_title_visibility(NSWindowTitleVisibility::Hidden);
    for kind in [NSWindowButton::CloseButton, NSWindowButton::MiniaturizeButton, NSWindowButton::ZoomButton] {
        if let Some(button) = window.standard_button(kind) {
            button.set_hidden(true);
        }
    }
}

/// Opens the window of [`run`], which lives as long as the answer is kept. The caller runs the system's event loop.
#[doc(hidden)]
pub fn open(options: WindowOptions, build: impl FnOnce(&mut Ui) -> Box<dyn App>) -> io::Result<Retained<NSWindow>> {
    let mtm = MainThreadMarker::new().expect("open a window on the main thread");
    let mut renderer = Renderer::new()?;
    renderer.set_clear(options.clear);
    let menus = options.menus;
    let app = NSApplication::shared(mtm);
    // Without activation the app stays out of the Dock and the menu bar.
    let policy = if options.activate {
        NSApplicationActivationPolicy::Regular
    } else {
        NSApplicationActivationPolicy::Accessory
    };
    app.set_activation_policy(policy);
    if options.activate {
        menu::install(mtm, &app, &options.title, &menus);
    }
    let rect = CGRect::new(0., 0., options.width, options.height);
    let mut style = NSWindowStyleMask::Titled
        | NSWindowStyleMask::Closable
        | NSWindowStyleMask::Miniaturizable
        | NSWindowStyleMask::Resizable;
    if !options.decorations {
        style = style | NSWindowStyleMask::FullSizeContentView;
    }
    let window = NSWindow::with_content(mtm, rect, style, NSBackingStoreType::Buffered, false);
    window.set_title(&NSString::from_text(&options.title));
    window.set_accepts_mouse_moved(true);
    if !options.decorations {
        take_title_bar(&window);
    }
    if let Some((width, height)) = options.min_size {
        window.set_least_content(CGSize { width, height });
    }
    let view = OrganzaView::new(mtm, rect);
    // The page sits in a plain view, so that the system's glass can go under it.
    let content = NSView::with_frame(mtm, rect);
    view.set_autoresizing_mask(NSAutoresizingMaskOptions::WidthSizable | NSAutoresizingMaskOptions::HeightSizable);
    content.add_subview(&view);
    window.set_content_view(Some(&content));
    let c = options.clear;
    window.set_background_color(Some(&NSColor::srgb(c.r.into(), c.g.into(), c.b.into(), c.a.into())));
    window.make_first_responder(Some(&view));
    let tracking = NSTrackingAreaOptions::MouseEnteredAndExited
        | NSTrackingAreaOptions::ActiveAlways
        | NSTrackingAreaOptions::InVisibleRect;
    // SAFETY: the view is a responder, which has the methods for the pointer, and the area is its own.
    let area = unsafe { NSTrackingArea::new(rect, tracking, Some(view.as_object()), None) };
    view.add_tracking_area(&area);
    // SAFETY: the view follows both protocols. The window and the application hold their delegate as a weak
    // reference, which is empty once the view is gone.
    unsafe {
        window.set_delegate(Some(view.as_object()));
        app.set_delegate(Some(view.as_object()));
    }
    window.center();
    let scale = window.scale();

    let layer = CAMetalLayer::new();
    layer.set_device(Some(renderer.device()));
    layer.set_pixel_format(MTLPixelFormat::BGRA8Unorm);
    layer.set_framebuffer_only(true);
    layer.set_opaque(true);
    layer.set_contents_scale(scale);
    layer.set_drawable_size(CGSize { width: options.width * scale, height: options.height * scale });
    view.set_layer(Some(&layer));
    view.set_wants_layer(true);

    let text = CoreText::with_app_fonts(&renderer, options.fonts);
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

    if options.maximized || options.fit_screen && !has_room(mtm, window.frame().size) {
        window.zoom(None);
    }
    if options.activate {
        window.make_key_and_order_front(None);
        app.activate();
    } else {
        // Shown in front of the other apps' windows, but never key: the keyboard stays where it was.
        window.order_front_regardless();
    }
    Ok(window)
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
