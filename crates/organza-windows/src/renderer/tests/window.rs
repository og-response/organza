//! Frames shown in a real window, which takes no focus and lies behind every other.

use std::ffi::{c_char, c_void};
use std::ptr;

use organza::style::LengthPercentageAuto;

use super::*;
use crate::sys::d3d::WaitForSingleObject;
use crate::sys::{HResult, Hwnd};

#[link(name = "user32")]
unsafe extern "system" {
    fn CreateWindowExA(
        extended: u32,
        class: *const c_char,
        title: *const c_char,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: Hwnd,
        menu: *mut c_void,
        instance: *mut c_void,
        given: *mut c_void,
    ) -> Hwnd;
    fn SetWindowPos(window: Hwnd, after: Hwnd, x: i32, y: i32, width: i32, height: i32, flags: u32) -> i32;
    fn DestroyWindow(window: Hwnd) -> i32;
    fn GetDC(window: Hwnd) -> Handle;
    fn ReleaseDC(window: Hwnd, context: Handle) -> i32;
    fn PrintWindow(window: Hwnd, context: Handle, flags: u32) -> i32;
}

/// What a picture of GDI is: `BITMAPINFOHEADER`.
#[repr(C)]
struct PictureInfo {
    size: u32,
    width: i32,
    height: i32,
    planes: u16,
    bits: u16,
    rest: [u32; 6],
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateCompatibleDC(context: Handle) -> Handle;
    fn CreateDIBSection(
        context: Handle,
        info: *const PictureInfo,
        usage: u32,
        bits: *mut *mut c_void,
        section: Handle,
        offset: u32,
    ) -> Handle;
    fn SelectObject(context: Handle, object: Handle) -> Handle;
    fn DeleteObject(object: Handle) -> i32;
    fn DeleteDC(context: Handle) -> i32;
}

/// A window of the system's class for labels, which needs no messages of ours.
struct TestWindow(Hwnd);

impl TestWindow {
    /// The window as an app makes it: with no picture of GDI behind its buffers.
    fn new(width: i32, height: i32) -> TestWindow {
        const NO_REDIRECTION_BITMAP: u32 = 0x20_0000;
        TestWindow::with(NO_REDIRECTION_BITMAP, width, height)
    }

    fn with(more: u32, width: i32, height: i32) -> TestWindow {
        const POPUP: u32 = 0x8000_0000;
        const TOOL_WINDOW_NOT_ACTIVATED: u32 = 0x80 | 0x0800_0000;
        let none = ptr::null_mut;
        // SAFETY: the class is the system's, and both texts end with a zero.
        let window = unsafe {
            let (class, title) = (c"STATIC".as_ptr(), c"organza".as_ptr());
            let style = TOOL_WINDOW_NOT_ACTIVATED | more;
            CreateWindowExA(style, class, title, POPUP, 0, 0, width, height, none(), none(), none(), none())
        };
        assert!(!window.is_null(), "the system makes no window");
        let window = TestWindow(window);
        window.place(width, height);
        window
    }

    /// Shows the window at a size, behind every other and without the focus.
    fn place(&self, width: i32, height: i32) {
        const BOTTOM: Hwnd = 1 as Hwnd;
        const NO_ACTIVATE_AND_SHOW: u32 = 0x10 | 0x40;
        // SAFETY: the window is this test's own.
        assert_ne!(unsafe { SetWindowPos(self.0, BOTTOM, 0, 0, width, height, NO_ACTIVATE_AND_SHOW) }, 0);
    }
}

/// How a window shows another: `DWM_THUMBNAIL_PROPERTIES`.
#[repr(C, packed(1))]
struct Thumbnail {
    given: u32,
    to: [i32; 4],
    from: [i32; 4],
    opacity: u8,
    visible: i32,
    client_only: i32,
}

#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmRegisterThumbnail(to: Hwnd, from: Hwnd, thumbnail: *mut isize) -> HResult;
    fn DwmUpdateThumbnailProperties(thumbnail: isize, properties: *const Thumbnail) -> HResult;
    fn DwmUnregisterThumbnail(thumbnail: isize) -> HResult;
    fn DwmFlush() -> HResult;
}

impl TestWindow {
    /// The pixels of the window as the compositor shows them. It is asked through a second window,
    /// as `PrintWindow` has only black for one with no picture of GDI.
    fn composed(&self, width: usize, height: usize) -> Vec<u8> {
        const TO_AND_VISIBLE_AND_CLIENT_ONLY: u32 = 0x1 | 0x8 | 0x10;
        let mirror = TestWindow::with(0, width as i32, height as i32);
        let properties = Thumbnail {
            given: TO_AND_VISIBLE_AND_CLIENT_ONLY,
            to: [0, 0, width as i32, height as i32],
            from: [0; 4],
            opacity: 255,
            visible: 1,
            client_only: 1,
        };
        let mut thumbnail = 0;
        // SAFETY: both windows live on this thread until the thumbnail is given back.
        unsafe {
            assert_eq!(DwmRegisterThumbnail(mirror.0, self.0, &mut thumbnail), HResult::OK);
            assert_eq!(DwmUpdateThumbnailProperties(thumbnail, &properties), HResult::OK);
            // The frame that is being composed now may have begun before the thumbnail.
            assert_eq!((DwmFlush(), DwmFlush()), (HResult::OK, HResult::OK));
            let pixels = mirror.printed(width, height);
            assert_eq!(DwmUnregisterThumbnail(thumbnail), HResult::OK);
            pixels
        }
    }

    /// The pixels that the system gives of the window: BGRA, top first.
    fn printed(&self, width: usize, height: usize) -> Vec<u8> {
        const RENDER_FULL_CONTENT: u32 = 2;
        let info = PictureInfo {
            size: size_of::<PictureInfo>() as u32,
            width: width as i32,
            height: -(height as i32),
            planes: 1,
            bits: 32,
            rest: [0; 6],
        };
        // SAFETY: the picture has as many pixels as are read of it, and all that is made is given back.
        unsafe {
            let screen = GetDC(ptr::null_mut());
            let context = CreateCompatibleDC(screen);
            let mut bits = ptr::null_mut();
            let picture = CreateDIBSection(context, &info, 0, &mut bits, ptr::null_mut(), 0);
            assert!(!picture.is_null());
            let before = SelectObject(context, picture);
            assert_ne!(PrintWindow(self.0, context, RENDER_FULL_CONTENT), 0);
            let mut pixels = std::slice::from_raw_parts(bits.cast::<u8>(), width * height * 4).to_vec();
            // GDI has no alpha and leaves anything in its place.
            pixels.iter_mut().skip(3).step_by(4).for_each(|alpha| *alpha = 255);
            SelectObject(context, before);
            DeleteObject(picture);
            DeleteDC(context);
            ReleaseDC(ptr::null_mut(), screen);
            pixels
        }
    }
}

impl Drop for TestWindow {
    fn drop(&mut self) {
        // SAFETY: the window is this test's own, made on this thread.
        unsafe { DestroyWindow(self.0) };
    }
}

fn window_renderer(window: &TestWindow, software: bool, partial: bool) -> Renderer {
    SOFTWARE.set(software);
    PARTIAL.set(partial);
    let renderer = Renderer::for_window(window.0).unwrap();
    SOFTWARE.set(false);
    PARTIAL.set(false);
    renderer
}

/// Waits until the window takes a frame, and shows `ui` in it.
fn show(renderer: &mut Renderer, ui: &Ui) {
    let ready = renderer.frame_ready().expect("buffers that say when they are ready");
    // SAFETY: the handle lives as long as the renderer's buffers.
    assert_eq!(unsafe { WaitForSingleObject(ready, 2000) }, 0, "the window takes no frame");
    assert!(renderer.present(ui).unwrap(), "the frame is shown");
}

/// The ways to draw into a window: software or not, and only what changed or all.
const WAYS: [(bool, bool); 3] = [(false, false), (true, false), (true, true)];

#[test]
fn a_window_shows_the_pixels_of_a_picture() {
    for (software, partial) in WAYS {
        let window = TestWindow::new(200, 130);
        let mut renderer = window_renderer(&window, software, partial);
        renderer.resize(200, 130).unwrap();
        let slots: Vec<Slot> = (0..5).map(|_| Slot::default()).collect();
        let page = damage_page(&slots[0], &slots[1], &slots[2], &slots[3], &slots[4]);
        let mut ui = Ui::new(Box::new(FakeText::default()), size(200., 130.), 1., page);
        let [list, card, square, row, _] = [0, 1, 2, 3, 4].map(|k| slots[k].get().unwrap());
        for step in 0..12 {
            match step {
                1 => ui.set_bg(row, rgb(0xc03020)),
                2 => ui.set_paint(square, |p| p.bg = rgb(0x30c060)),
                3 => ui.scroll_to(list, 13.5),
                5 => ui.set_style(square, |s| s.inset.left = LengthPercentageAuto::Length(150.)),
                6 => ui.set_style(square, |s| s.inset.left = LengthPercentageAuto::Length(170.)),
                8 => ui.set_paint(card, |p| p.opacity = 0.5),
                _ => {}
            }
            ui.prepare();
            show(&mut renderer, &ui);
            let whole = renderer_on(software, false).capture(&ui, 200, 130).unwrap();
            let differ = far(&renderer.shown, &whole, 200, 0);
            assert!(differ.is_empty(), "software {software}, partial {partial}, step {step}: {} pixels", differ.len());
        }
        let expected = if partial { 4 } else { 0 };
        assert!(renderer.painter.partial_frames >= expected, "{} partial frames", renderer.painter.partial_frames);
    }
}

#[test]
#[ignore = "needs a desktop with a compositor"]
fn the_compositor_has_the_pixels_of_the_page() {
    for (software, partial) in WAYS {
        let window = TestWindow::new(200, 130);
        let mut renderer = window_renderer(&window, software, partial);
        renderer.resize(200, 130).unwrap();
        for degrees in [0., 17., 45.] {
            let ui = turned_ui(1., degrees);
            // The compositor has a frame once the one after it was taken.
            for _ in 0..3 {
                show(&mut renderer, &ui);
            }
            let whole = renderer_on(software, false).capture(&ui, 200, 130).unwrap();
            let composed = window.composed(200, 130);
            let differ = far(&composed, &whole, 200, 0);
            let first = differ.first().map(|&(x, y)| (pixel(&composed, 200, x, y), pixel(&whole, 200, x, y)));
            assert!(first.is_none(), "software {software}, partial {partial}: {} pixels, {first:?}", differ.len());
        }
    }
}

#[test]
fn the_buffers_follow_the_size_of_the_window() {
    for (software, partial) in WAYS {
        let window = TestWindow::new(120, 80);
        let mut renderer = window_renderer(&window, software, partial);
        assert!(renderer.frame_ready().is_none(), "no buffers before the first size");
        let mut ui = Ui::new(Box::new(FakeText::default()), size(120., 80.), 1., shortcut_page(0xfafafa, 1.));
        ui.prepare();
        assert!(!renderer.present(&ui).unwrap(), "and no frame");
        for (w, h) in [(120, 80), (300, 200), (1, 1), (90, 210), (90, 210)] {
            window.place(w, h);
            renderer.resize(w as u32, h as u32).unwrap();
            ui.set_viewport(size(w as f32, h as f32), 1.);
            ui.prepare();
            for _ in 0..3 {
                show(&mut renderer, &ui);
                let whole = renderer_on(software, false).capture(&ui, w as usize, h as usize).unwrap();
                assert!(renderer.shown == whole, "software {software}, partial {partial}, {w} by {h}");
            }
        }
        renderer.resize(0, 0).unwrap();
        assert!(!renderer.present(&ui).unwrap(), "a minimized window takes no frame");
        renderer.resize(90, 210).unwrap();
        show(&mut renderer, &ui);
    }
}

#[test]
fn a_window_goes_on_after_its_device_is_lost() {
    for (software, partial) in WAYS {
        let window = TestWindow::new(200, 130);
        let mut renderer = window_renderer(&window, software, partial);
        renderer.resize(200, 130).unwrap();
        let mut ui = turned_ui(1., 17.);
        show(&mut renderer, &ui);
        let before = renderer.shown.clone();
        let (mask, _) = renderer.atlases();
        mask.borrow_mut().allocate(4, 4);
        SOFTWARE.set(software);
        PARTIAL.set(partial);
        renderer.start_over().unwrap();
        SOFTWARE.set(false);
        PARTIAL.set(false);
        assert!(mask.borrow_mut().take_lost(), "the text system learns of it");
        ui.prepare();
        show(&mut renderer, &ui);
        assert!(renderer.shown == before, "software {software}, partial {partial}");
    }
}

#[test]
fn a_hidden_window_that_is_shown_again_has_the_same_pixels() {
    let window = TestWindow::new(200, 130);
    let mut renderer = window_renderer(&window, false, false);
    renderer.resize(200, 130).unwrap();
    let mut ui = turned_ui(1., 45.);
    show(&mut renderer, &ui);
    let before = renderer.shown.clone();
    ui.trim_memory(Trim::Hidden);
    renderer.trim(Trim::Hidden);
    ui.prepare();
    show(&mut renderer, &ui);
    assert!(renderer.shown == before);
}
