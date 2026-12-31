//! Frames shown in a real window, which takes no focus and lies behind every other.

use std::ffi::{c_char, c_void};
use std::ptr;

use organza::style::LengthPercentageAuto;

use super::*;
use crate::sys::win32::{DestroyWindow, SetWindowPos, WaitForSingleObject};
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
pub struct TestWindow(pub Hwnd);

impl TestWindow {
    pub fn new(width: i32, height: i32) -> TestWindow {
        let window = TestWindow::not_shown(width, height);
        window.place(width, height);
        window
    }

    /// The window as an app makes it: with no picture of GDI behind its buffers.
    fn not_shown(width: i32, height: i32) -> TestWindow {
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
        TestWindow(window)
    }

    /// Shows the window at a size, behind every other and without the focus.
    pub fn place(&self, width: i32, height: i32) {
        const BOTTOM: Hwnd = 1 as Hwnd;
        const NO_ACTIVATE_AND_SHOW: u32 = 0x10 | 0x40;
        assert_ne!(SetWindowPos(self.0, BOTTOM, 0, 0, width, height, NO_ACTIVATE_AND_SHOW), 0);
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
        mirror.place(width as i32, height as i32);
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
        DestroyWindow(self.0);
    }
}

fn window_renderer(window: &TestWindow, software: bool, redraw: Redraw) -> Renderer {
    SETTINGS.set((software, redraw));
    let renderer = Renderer::for_window(window.0).unwrap();
    SETTINGS.set((false, Redraw::Whole));
    renderer
}

/// Waits until the window takes a frame, and shows `ui` in it.
pub fn show(renderer: &mut Renderer, ui: &Ui) {
    // Before the first frame there is nothing to wait for.
    if let Some(ready) = renderer.frame_ready() {
        assert_eq!(WaitForSingleObject(ready, 2000), 0, "the window takes no frame");
    }
    let shown = renderer.present(ui).unwrap();
    let made_anew = renderer.window.as_ref().unwrap().screen.is_none();
    let why = if made_anew { "the device was made anew" } else { "the system says that nothing of it is seen" };
    assert!(shown, "the frame is not shown: {why}, software {}", renderer.software);
}

/// The pixels of the last frame in the window, unless its device was gone.
pub(crate) fn read_last(renderer: &Renderer) -> Option<&Vec<u8>> {
    renderer.window.as_ref()?.last.as_ref()
}

/// The pixels of the last frame in the window.
pub fn last(renderer: &Renderer) -> &Vec<u8> {
    read_last(renderer).expect("a frame")
}

/// The ways to draw into a window: software or not, and only what changed or all.
const ON_WINDOWS: [(bool, Redraw); 6] = [
    (false, Redraw::Whole),
    (false, WAYS[1]),
    (false, OVER_THE_LAST),
    (true, Redraw::Whole),
    (true, WAYS[0]),
    (true, OVER_THE_LAST),
];
/// The way that takes pixels from the last frame, for small pages.
const OVER_THE_LAST: Redraw = Redraw::Changes(Some((How::Copies, 0.6)));

#[test]
fn a_window_shows_the_pixels_of_a_picture() {
    for (software, redraw) in ON_WINDOWS {
        let window = TestWindow::new(200, 130);
        let mut renderer = window_renderer(&window, software, redraw);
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
            let whole = renderer_on(software, Redraw::Whole).capture(&ui, 200, 130).unwrap();
            let differ = far(last(&renderer), &whole, 200, 0);
            assert!(differ.is_empty(), "software {software}, {redraw:?}, step {step}: {} pixels", differ.len());
        }
        let expected = if redraw == Redraw::Whole { 0 } else { 4 };
        assert!(
            painter(&mut renderer).partial_frames >= expected,
            "{} partial frames",
            painter(&mut renderer).partial_frames
        );
    }
}

#[test]
#[ignore = "needs a desktop with a compositor"]
fn the_compositor_has_the_pixels_of_the_page() {
    for (software, redraw) in ON_WINDOWS {
        let window = TestWindow::new(200, 130);
        let mut renderer = window_renderer(&window, software, redraw);
        renderer.resize(200, 130).unwrap();
        for degrees in [0., 17., 45.] {
            let ui = turned_ui(1., degrees);
            // The compositor has a frame once the one after it was taken.
            for _ in 0..3 {
                show(&mut renderer, &ui);
            }
            let whole = renderer_on(software, Redraw::Whole).capture(&ui, 200, 130).unwrap();
            let composed = window.composed(200, 130);
            let differ = far(&composed, &whole, 200, 0);
            let first = differ.first().map(|&(x, y)| (pixel(&composed, 200, x, y), pixel(&whole, 200, x, y)));
            assert!(first.is_none(), "software {software}, {redraw:?}: {} pixels, {first:?}", differ.len());
        }
    }
}

#[test]
#[ignore = "needs a desktop with a compositor"]
fn what_the_last_frame_does_not_reach_has_the_colour_below_the_page() {
    for (software, redraw) in ON_WINDOWS {
        let window = TestWindow::new(200, 130);
        let mut renderer = window_renderer(&window, software, redraw);
        renderer.set_clear(rgb(0x30c060));
        renderer.resize(200, 130).unwrap();
        let slot = Slot::default();
        let page = div().size_full().child(div().size_full().slot(&slot));
        let mut ui = Ui::new(Box::new(FakeText::default()), size(200., 130.), 1., page);
        // The page has no background at first, then one, the same with other buffers, and then another.
        for colour in [0x30c060, 0x2060c0, 0x2060c0, 0x808080] {
            window.place(200, 130);
            renderer.resize(200, 130).unwrap();
            if colour != 0x30c060 {
                ui.set_bg(slot.get().unwrap(), rgb(colour));
            }
            ui.prepare();
            for _ in 0..3 {
                show(&mut renderer, &ui);
            }
            // The window is larger before the next frame is there.
            window.place(260, 170);
            let composed = window.composed(260, 170);
            let colours = [(100, 60), (230, 60), (100, 150), (250, 160)].map(|(x, y)| pixel(&composed, 260, x, y));
            let [_, r, g, b] = u32::to_be_bytes(colour);
            assert_eq!(colours, [[b, g, r, 255]; 4], "software {software}, {redraw:?}, {colour:06x}");
            renderer.resize(260, 170).unwrap();
        }
    }
}

#[test]
fn the_buffers_follow_the_size_of_the_window() {
    for (software, redraw) in ON_WINDOWS {
        let window = TestWindow::new(120, 80);
        let mut renderer = window_renderer(&window, software, redraw);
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
                let whole = renderer_on(software, Redraw::Whole).capture(&ui, w as usize, h as usize).unwrap();
                assert!(*last(&renderer) == whole, "software {software}, {redraw:?}, {w} by {h}");
            }
        }
        renderer.resize(0, 0).unwrap();
        assert!(!renderer.present(&ui).unwrap(), "a minimized window takes no frame");
        renderer.resize(90, 210).unwrap();
        show(&mut renderer, &ui);
    }
}

/// A page of 200 by 130 points with a box on it, which has `glass` below it or a colour.
fn glass_page(slot: &Slot) -> Ui {
    let card = div().absolute().left(20.).top(20.).size(60.).bg(rgb(0x3060c0));
    let page = div().size_full().slot(slot).bg(rgb(0xf0f0f0)).child(card);
    let mut ui = Ui::new(Box::new(FakeText::default()), size(200., 130.), 1., div().size_full().child(page));
    ui.set_native_glass(true);
    ui.set_dark_glass(false);
    ui
}

/// How the buffers of the last frame got into the window.
fn way(renderer: &Renderer) -> Way {
    renderer.window.as_ref().unwrap().screen.as_ref().unwrap().way
}

/// Puts glass behind the page of [`glass_page`], or takes it away.
fn set_glass(ui: &mut Ui, slot: &Slot, on: bool) {
    let old = slot.get().unwrap();
    let card = div().absolute().left(20.).top(20.).size(60.).bg(rgb(0x3060c0));
    let page = div().size_full().slot(slot).bg(rgb(0xf0f0f0)).child(card);
    let host = ui.parent(old).unwrap();
    ui.remove(old);
    ui.append(host, if on { page.glass(Glass::Window) } else { page });
    ui.prepare();
}

#[test]
fn a_page_with_glass_leaves_what_it_does_not_cover_to_the_system() {
    for (software, redraw) in ON_WINDOWS {
        let window = TestWindow::new(200, 130);
        let mut renderer = window_renderer(&window, software, redraw);
        renderer.resize(200, 130).unwrap();
        let slot = Slot::default();
        let mut ui = glass_page(&slot);
        for glass in [false, true, true, false, true] {
            set_glass(&mut ui, &slot, glass);
            for _ in 0..3 {
                show(&mut renderer, &ui);
                let wanted = if glass { Way::Glass } else { Way::Composed };
                assert_eq!(way(&renderer), wanted, "software {software}, {redraw:?}");
                let around = if glass { [0; 4] } else { [0xf0, 0xf0, 0xf0, 255] };
                assert_eq!(pixel(last(&renderer), 200, 150, 100), around);
                assert_eq!(pixel(last(&renderer), 200, 50, 50), [0xc0, 0x60, 0x30, 255]);
            }
        }
        // The buffers of a page with glass follow the size of the window too.
        window.place(260, 170);
        renderer.resize(260, 170).unwrap();
        ui.set_viewport(size(260., 170.), 1.);
        ui.prepare();
        show(&mut renderer, &ui);
        assert_eq!(pixel(last(&renderer), 260, 250, 160), [0; 4]);
    }
}

#[test]
fn a_page_that_gets_glass_without_a_word_before_is_shown_over_its_colour() {
    let window = TestWindow::new(200, 130);
    let mut renderer = window_renderer(&window, true, WAYS[0]);
    renderer.set_clear(rgb(0x30c060));
    renderer.resize(200, 130).unwrap();
    let slot = Slot::default();
    let page = div().size_full().child(div().size_full().slot(&slot).bg(rgb(0xf0f0f0)));
    let mut ui = Ui::new(Box::new(FakeText::default()), size(200., 130.), 1., page);
    ui.set_native_glass(true);
    for (glass, around) in [(false, [0xf0, 0xf0, 0xf0, 255]), (true, [0x60, 0xc0, 0x30, 255])] {
        set_glass(&mut ui, &slot, glass);
        show(&mut renderer, &ui);
        assert_eq!((way(&renderer), pixel(last(&renderer), 200, 150, 100)), (Way::Plain, around));
    }
}

#[test]
fn a_page_with_glass_goes_on_after_its_device_is_lost() {
    let window = TestWindow::new(200, 130);
    let mut renderer = window_renderer(&window, true, WAYS[0]);
    renderer.resize(200, 130).unwrap();
    let slot = Slot::default();
    let mut ui = glass_page(&slot);
    set_glass(&mut ui, &slot, true);
    show(&mut renderer, &ui);
    renderer.start_over().unwrap();
    ui.prepare();
    show(&mut renderer, &ui);
    assert_eq!(way(&renderer), Way::Glass);
    assert_eq!(pixel(last(&renderer), 200, 150, 100), [0; 4]);
}

#[test]
#[ignore = "needs a desktop with a compositor"]
fn the_compositor_shows_a_page_with_glass() {
    let window = TestWindow::new(200, 130);
    let mut renderer = window_renderer(&window, true, WAYS[0]);
    renderer.resize(200, 130).unwrap();
    let slot = Slot::default();
    let mut ui = glass_page(&slot);
    for glass in [true, false, true] {
        set_glass(&mut ui, &slot, glass);
        for _ in 0..3 {
            show(&mut renderer, &ui);
        }
        let composed = window.composed(200, 130);
        assert_eq!(pixel(&composed, 200, 50, 50), [0xc0, 0x60, 0x30, 255], "the box, with glass {glass}");
        let page = pixel(&composed, 200, 150, 100);
        assert_eq!(page == [0xf0, 0xf0, 0xf0, 255], !glass, "{page:?} around it, with glass {glass}");
    }
}

#[test]
fn a_window_goes_on_after_its_device_is_lost() {
    for (software, redraw) in ON_WINDOWS {
        let window = TestWindow::new(200, 130);
        let mut renderer = window_renderer(&window, software, redraw);
        renderer.resize(200, 130).unwrap();
        let mut ui = turned_ui(1., 17.);
        show(&mut renderer, &ui);
        let before = last(&renderer).clone();
        let (mask, _) = renderer.atlases();
        mask.borrow_mut().allocate(4, 4);
        renderer.start_over().unwrap();
        assert!(mask.borrow_mut().take_lost(), "the text system learns of it");
        ui.prepare();
        show(&mut renderer, &ui);
        assert!(*last(&renderer) == before, "software {software}, {redraw:?}");
    }
}

#[test]
fn a_page_made_while_the_device_is_on_its_way_is_whole_in_the_first_frame() {
    let page = |renderer: &Renderer| {
        let mut ui = Ui::new(Box::new(Text::new(renderer)), size(200., 130.), 1., div().size_full());
        for n in 0..12 {
            let dots = format!(r#"<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="{}"/></svg>"#, n + 1);
            let id = ui.add_icon(Icon::from_svg(&dots).unwrap());
            let at = (16. * n as f32, 10. * n as f32);
            ui.append(ui.root(), icon(id).size(20.).absolute().left(at.0).top(at.1).text_color(rgb(0x3060c0)));
        }
        ui.prepare();
        ui
    };
    for (software, redraw) in ON_WINDOWS {
        let window = TestWindow::new(200, 130);
        let mut renderer = window_renderer(&window, software, redraw);
        let ui = page(&renderer);
        assert!(renderer.painter.now().is_none(), "nothing waited for the device");
        renderer.resize(200, 130).unwrap();
        assert!(renderer.painter.now().is_none());
        show(&mut renderer, &ui);
        let mut other = renderer_on(software, Redraw::Whole);
        let whole = page(&other);
        let whole = other.capture(&whole, 200, 130).unwrap();
        assert!(whole.chunks(4).any(|p| p[0] > p[2]), "the icons are there");
        assert!(*last(&renderer) == whole, "software {software}, {redraw:?}");
    }
}

#[test]
fn what_two_frames_changed_in_one_place_is_blended_once() {
    let window = TestWindow::new(200, 130);
    let mut renderer = window_renderer(&window, true, WAYS[0]);
    renderer.resize(200, 130).unwrap();
    let boxes: [Slot; 2] = Default::default();
    // Each covers half of the other, and nothing opaque is below them.
    let half = |slot: &Slot, top: f32| {
        div().absolute().left(4.).top(top).w(60.).h(56.).bg(rgb(0x3060c0).opacity(0.5)).rounded(9.).slot(slot)
    };
    let page = div().size_full().child(half(&boxes[0], 4.)).child(half(&boxes[1], 36.));
    let mut ui = Ui::new(Box::new(FakeText::default()), size(200., 130.), 1., page);
    for step in 0..8 {
        let node = boxes[step % 2].get().unwrap();
        ui.set_bg(node, rgb(0x301000 * (step as u32 % 5)).opacity(0.5));
        ui.prepare();
        show(&mut renderer, &ui);
        let whole = renderer_on(true, Redraw::Whole).capture(&ui, 200, 130).unwrap();
        let differ = far(last(&renderer), &whole, 200, 0);
        assert!(differ.is_empty(), "step {step}: {} pixels, the first {:?}", differ.len(), differ[0]);
    }
    assert!(painter(&mut renderer).partial_frames >= 4, "{} partial frames", painter(&mut renderer).partial_frames);
}

#[test]
fn whatever_changes_or_scrolls_a_window_has_the_pixels_of_a_whole_frame() {
    let mut fresh = renderer_on(true, Redraw::Whole);
    for seed in 1..=12 {
        let mut next = numbers(0x9E37_79B9_7F4A_7C15 ^ seed);
        let scale = [1., 1.25, 1.5][seed as usize % 3];
        let (w, h) = ((200. * scale) as usize, (130. * scale) as usize);
        let mut ui = any_page(scale, &mut next);
        let window = TestWindow::new(w as i32, h as i32);
        let mut renderer = window_renderer(&window, true, OVER_THE_LAST);
        renderer.resize(w as u32, h as u32).unwrap();
        for step in 0..25 {
            change(&mut ui, &mut next);
            ui.prepare();
            show(&mut renderer, &ui);
            let differ = far(last(&renderer), &fresh.capture(&ui, w, h).unwrap(), w, 0);
            assert!(differ.is_empty(), "seed {seed}, step {step}: {:?}", &differ[..differ.len().min(8)]);
        }
        assert!(painter(&mut renderer).partial_frames > 5, "seed {seed}: too few frames were partial");
    }
}

#[test]
fn a_window_takes_its_first_frame_before_it_is_shown() {
    for (software, redraw) in ON_WINDOWS {
        let window = TestWindow::not_shown(200, 130);
        let mut renderer = window_renderer(&window, software, redraw);
        renderer.resize(200, 130).unwrap();
        let ui = turned_ui(1., 17.);
        show(&mut renderer, &ui);
        let before = last(&renderer).clone();
        window.place(200, 130);
        show(&mut renderer, &ui);
        assert!(*last(&renderer) == before, "software {software}, {redraw:?}");
    }
}

#[test]
fn a_hidden_window_that_is_shown_again_has_the_same_pixels() {
    let window = TestWindow::new(200, 130);
    let mut renderer = window_renderer(&window, false, Redraw::Whole);
    renderer.resize(200, 130).unwrap();
    let mut ui = turned_ui(1., 45.);
    show(&mut renderer, &ui);
    let before = last(&renderer).clone();
    ui.trim_memory(Trim::Hidden);
    renderer.trim(Trim::Hidden);
    ui.prepare();
    show(&mut renderer, &ui);
    assert!(*last(&renderer) == before);
}
