//! The renderer in a window. No Vulkan of Windows and Linux has the same kind, so here it is one of Windows, which is
//! never shown.

use std::ffi::c_void;
use std::ptr;
use std::sync::{Mutex, MutexGuard, PoisonError};

use super::*;

#[allow(non_snake_case)]
#[link(name = "user32")]
unsafe extern "system" {
    fn CreateWindowExA(
        extra: u32,
        class: *const u8,
        title: *const u8,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: *mut c_void,
        menu: *mut c_void,
        module: *mut c_void,
        data: *mut c_void,
    ) -> *mut c_void;
    fn SetWindowPos(window: *mut c_void, after: *mut c_void, x: i32, y: i32, w: i32, h: i32, flags: u32) -> i32;
    fn DestroyWindow(window: *mut c_void) -> i32;
}

#[allow(non_snake_case)]
#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetModuleHandleW(name: *const u16) -> *mut c_void;
}

/// A window without a frame, which nobody sees. There is one at a time, as in every program.
struct Hidden(*mut c_void, #[expect(dead_code, reason = "it is held")] MutexGuard<'static, ()>);

static ONE: Mutex<()> = Mutex::new(());

impl Hidden {
    fn new(width: i32, height: i32) -> Hidden {
        const POPUP: u32 = 0x8000_0000;
        let one = ONE.lock().unwrap_or_else(PoisonError::into_inner);
        let none = ptr::null_mut();
        let class = c"STATIC".as_ptr().cast();
        // SAFETY: the class is one of the system's, and nothing else is given.
        let window =
            unsafe { CreateWindowExA(0, class, ptr::null(), POPUP, 0, 0, width, height, none, none, none, none) };
        assert!(!window.is_null(), "{}", io::Error::last_os_error());
        Hidden(window, one)
    }

    fn resize(&self, width: i32, height: i32) {
        /// Neither moved, nor brought to the front, nor given the keyboard.
        const SIZE_ONLY: u32 = 0x2 | 0x4 | 0x10;
        // SAFETY: the window is alive.
        assert!(unsafe { SetWindowPos(self.0, ptr::null_mut(), 0, 0, width, height, SIZE_ONLY) } != 0);
    }

    fn renderer(&self, redraw: Redraw) -> Renderer {
        SETTINGS.set((false, redraw));
        // SAFETY: the window outlives the renderer in every test, and nothing else draws into it.
        let renderer =
            unsafe { Renderer::for_window(Window::Windows { module: GetModuleHandleW(ptr::null()), window: self.0 }) };
        SETTINGS.set((false, Redraw::Whole));
        renderer.expect("a renderer for the window")
    }
}

impl Drop for Hidden {
    fn drop(&mut self) {
        // SAFETY: this thread made the window, and what drew into it is gone.
        unsafe { DestroyWindow(self.0) };
    }
}

fn page(row: &Slot) -> Ui {
    let row = div().absolute().left(20.).top(20.).w(40.).h(10.).bg(rgb(0x3060ff)).slot(row);
    let page = div().size_full().bg(rgb(0xffffff)).child(row);
    Ui::new(Box::new(FakeText::default()), size(320., 240.), 1., page)
}

#[test]
fn a_window_shows_frame_after_frame_and_takes_another_size() {
    let hidden = Hidden::new(320, 240);
    let row = Slot::default();
    let mut ui = page(&row);
    for redraw in [Redraw::Whole, WAYS[0], WAYS[1]] {
        hidden.resize(320, 240);
        let mut renderer = hidden.renderer(redraw);
        ui.prepare();
        assert!(!renderer.present(&ui).unwrap(), "a window that has no size yet takes no frame");
        renderer.resize(320, 240);
        let frame = |renderer: &mut Renderer, ui: &mut Ui, n: u32| {
            ui.set_bg(row.get().unwrap(), rgb(0x10203 * n));
            ui.prepare();
            // A new size may be refused once.
            assert!(renderer.present(ui).unwrap() || renderer.present(ui).unwrap(), "frame {n}");
        };
        for n in 0..8 {
            frame(&mut renderer, &mut ui, n);
        }
        assert_eq!(renderer.screen.as_ref().unwrap().size(), (320, 240));
        let drawn = renderer.painter.partial_frames;
        assert!(if redraw == Redraw::Whole { drawn == 0 } else { drawn > 3 }, "{drawn} frames drawn over the damage");
        hidden.resize(200, 100);
        renderer.resize(200, 100);
        for n in 0..3 {
            frame(&mut renderer, &mut ui, n);
        }
        assert_eq!(renderer.screen.as_ref().unwrap().size(), (200, 100));
        renderer.trim(Trim::Hidden);
        frame(&mut renderer, &mut ui, 9);
        renderer.resize(0, 0);
        assert!(!renderer.present(&ui).unwrap(), "a window without a size takes no frame");
    }
}

#[test]
fn a_window_goes_on_after_its_device_was_lost() {
    let hidden = Hidden::new(320, 240);
    let row = Slot::default();
    let mut ui = page(&row);
    let mut renderer = hidden.renderer(Redraw::Whole);
    renderer.resize(320, 240);
    ui.prepare();
    assert!(renderer.present(&ui).unwrap());
    renderer.painter.gpu.lose();
    assert!(!renderer.present(&ui).unwrap(), "the frame is asked for again");
    ui.prepare();
    assert!(renderer.present(&ui).unwrap() && renderer.painter.gpu.window().is_some());
}

#[test]
fn a_window_and_a_picture_have_the_same_pixels() {
    let hidden = Hidden::new(320, 240);
    let row = Slot::default();
    let mut ui = page(&row);
    ui.prepare();
    let mut renderer = hidden.renderer(Redraw::Whole);
    let picture = renderer.capture(&ui, 320, 240).unwrap();
    assert_eq!(picture, Renderer::new().unwrap().capture(&ui, 320, 240).unwrap());
}
