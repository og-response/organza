//! Organza on macOS: AppKit windows, each with a CAMetalLayer, and frames paced by a
//! display link that stops when nothing changes.
#![cfg(target_os = "macos")]
#![warn(missing_docs)]

mod access_element;
mod access_text;
mod alloc;
mod atlas;
mod bitmap;
mod blocks;
mod clipboard;
mod coretext;
mod decode;
mod file_dialog;
mod glass;
mod headless;
mod keys;
mod line_text;
mod menu;
mod notifications;
mod png;
mod program;
#[doc(hidden)]
pub mod reference;
mod renderer;
mod simple_shaper;
#[doc(hidden)]
pub mod sys;
mod view;
mod window_buttons;

use std::io;
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

use organza::{El, Size, Ui, WindowId, div};
use organza_shell::queue;

pub use alloc::PageAlloc;
pub use organza::{App, FrameInfo, WindowOptions};

pub use clipboard::SystemClipboard;
pub use coretext::CoreText;
pub use decode::{decode_image, decode_image_covering, decode_image_within, encode_png};
pub use decode::{load_image, load_image_covering, load_image_within};
pub use headless::Headless;
#[doc(hidden)]
pub use menu::build_bar;
pub use renderer::Renderer;
use sys::MainThreadMarker;
pub use sys::Retained;
use sys::appkit::{
    NSApplication, NSApplicationActivationPolicy, NSAutoresizingMaskOptions, NSBackingStoreType, NSColor, NSScreen,
    NSTrackingArea, NSTrackingAreaOptions, NSView, NSWindow, NSWindowStyleMask, NSWindowTitleVisibility,
};
use sys::foundation::NSString;
use sys::geometry::{CGPoint, CGRect, CGSize};
pub use sys::metal::MTLDevice;
use sys::metal::MTLPixelFormat;
pub use sys::quartz::CAMetalLayer;
use sys::runtime::ObjectType;
use view::{OrganzaView, State};

/// Runs `f` on the main thread with the window's Ui, and wakes the window so
/// the change is drawn. Callable from any thread. Calls from one thread run in
/// order. A call made before the window exists runs once it does, and a call
/// made after the window closed is dropped, unless another one is open by then.
/// Of several windows it is the oldest one that is open: [`on_window`] names one.
pub fn on_main(f: impl FnOnce(&mut Ui) + Send + 'static) {
    queue::push(Box::new(f));
}

/// Runs `f` on the page of `window`, as [`on_main`] does on that of the first
/// one. [`Ui::window_id`] names the window of a page.
pub fn on_window(window: WindowId, f: impl FnOnce(&mut Ui) + Send + 'static) {
    queue::push_to(window, Box::new(f));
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
/// The process is Organza's: this function runs the system's event loop, shows
/// a menu bar and ends the process when the window closes, or the last of those
/// that [`Ui::open_window`] opened. [`open`] is for a program that has all that
/// already.
///
/// A panic in the application, in a frame or in a handler of an event, prints
/// its message and aborts the process. It does not unwind out of this function:
/// the system's event loop is between the two, and a panic must not pass it.
pub fn run(options: WindowOptions, build: impl FnOnce(&mut Ui) -> Box<dyn App>) -> ! {
    let mtm = MainThreadMarker::new().expect("run on the main thread");
    let renderer = match Renderer::new() {
        Ok(renderer) => renderer,
        Err(err) => {
            eprintln!("organza: {err}");
            std::process::exit(1)
        }
    };
    let app = NSApplication::shared(mtm);
    let activate = options.activate;
    // Without activation the app stays out of the Dock and the menu bar.
    let policy =
        if activate { NSApplicationActivationPolicy::Regular } else { NSApplicationActivationPolicy::Accessory };
    app.set_activation_policy(policy);
    program::begin(options.title.clone(), activate, None);
    program::open(mtm, options, renderer, build);
    app.run();
    std::process::exit(0)
}

/// Opens the window in a program that has an event loop, a menu bar and windows
/// of its own, and answers at once. `build` is as in [`run`].
///
/// The program goes on when the window closes, and may then open another. While
/// the window has the keyboard, its menu bar takes the place of the program's.
/// The Quit item of that bar calls `quit`, and the program decides what to do.
/// [`App::closing`] runs when the window closes and when the application ends.
///
/// Call it on the main thread, once the application runs, and not from inside a
/// borrow that the program's own window events need: the windows of the program
/// hear at once that the keyboard went elsewhere.
///
/// The page opens more windows with [`Ui::open_window`], and this function opens
/// the first. An error of the kind `AlreadyExists` says that a window is open, and
/// [`bring_to_front`] shows it, and one of the kind `Unsupported`
/// that the system is older than macOS 14. Other errors are that this is not
/// the main thread and that the Mac has no usable Metal device.
pub fn open(
    options: WindowOptions,
    quit: impl Fn() + 'static,
    build: impl FnOnce(&mut Ui) -> Box<dyn App>,
) -> io::Result<()> {
    let mtm = MainThreadMarker::new().ok_or_else(|| io::Error::other("a window opens on the main thread"))?;
    if !NSView::has_display_links() {
        return Err(io::Error::new(io::ErrorKind::Unsupported, "the window needs macOS 14 or newer"));
    }
    program::end_closed();
    if program::first().is_some() {
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, "a window is open already"));
    }
    let renderer = Renderer::new()?;
    program::begin(options.title.clone(), true, Some(Rc::new(quit)));
    program::open(mtm, options, renderer, build);
    Ok(())
}

/// Shows the open window in front, with the keyboard, also when it was
/// minimized. Of several it is the oldest. Answers whether there is one. Call it
/// on the main thread.
pub fn bring_to_front() -> bool {
    let window = MainThreadMarker::new().and_then(|_| program::first()?.window());
    window.map(|window| to_front(&window)).is_some()
}

fn to_front(window: &NSWindow) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    window.deminiaturize(None);
    show(&NSApplication::shared(mtm), window, true);
}

/// Whether Metal's own display link paces the frames of the window now, as it does in a long animation. For tests.
#[doc(hidden)]
pub fn is_steady() -> bool {
    program::first().is_some_and(|view| view.is_steady())
}

/// Has the notifications of this program go to the system's list without a banner, for which macOS does not ask the
/// user. For tests.
#[doc(hidden)]
pub fn quiet_notifications() {
    notifications::be_quiet();
}

/// The points that a window leaves free on a screen that has room for it.
const SPARE: f64 = 40.;

/// Whether a window of this size in points fits on the main screen, beside the menu bar and the Dock.
fn has_room(mtm: MainThreadMarker, window: CGSize) -> bool {
    let Some(screen) = NSScreen::main(mtm) else { return true };
    let free = screen.visible_frame().size;
    window.width + SPARE <= free.width && window.height + SPARE <= free.height
}

/// Gives the page the place of the title bar. The window keeps its shadow, its round corners and the edges that resize
/// it.
fn take_title_bar(window: &NSWindow) {
    window.set_titlebar_transparent(true);
    window.set_title_visibility(NSWindowTitleVisibility::Hidden);
}

/// Makes the window with its view, its layer and its page, not shown yet.
fn make_window(
    mtm: MainThreadMarker,
    options: WindowOptions,
    mut renderer: Renderer,
    build: impl FnOnce(&mut Ui) -> Box<dyn App>,
) -> (Retained<NSWindow>, Retained<OrganzaView>) {
    renderer.set_clear(options.clear);
    let menus = options.menus;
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
    match options.window_buttons {
        _ if options.decorations => {}
        Some((x, y)) => view.keep_window_buttons(CGPoint { x, y }),
        None => window_buttons::hide(&window),
    }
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
    // SAFETY: the view follows the protocol. The window keeps it, and has no delegate when it lets go of it.
    unsafe { window.set_delegate(Some(view.as_object())) };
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
    view.place_window_buttons();
    if options.maximized || options.fit_screen && !has_room(mtm, window.frame().size) {
        window.zoom(None);
    }
    (window, view)
}

/// Shows the window in front. With `activate` it takes the keyboard.
fn show(app: &NSApplication, window: &NSWindow, activate: bool) {
    if activate {
        window.make_key_and_order_front(None);
        app.activate();
    } else {
        // Shown in front of the other apps' windows, but never key: the keyboard stays where it was.
        window.order_front_regardless();
    }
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
