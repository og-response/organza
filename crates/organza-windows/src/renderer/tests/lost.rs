//! A device that the system takes away, as when the driver is replaced or the GPU hangs.

use std::ffi::c_void;
use std::ptr;
use std::sync::{Mutex, MutexGuard, PoisonError};

use organza::Room;

use super::window::{TestWindow, last, show};
use super::*;
use crate::renderer::gpu::adapter;
use crate::renderer::layers::Images;
use crate::sys::com::{Com, IUnknown, Interface, interface};
use crate::sys::d3d::*;
use crate::sys::win32::WaitForSingleObject;
use crate::sys::{HResult, Hwnd};

interface! {
    /// `ID3D12Device5` as far as these tests need it. What it can do more is called by its place, see [`Doomed::remove`].
    ID3D12Device5, ID3D12Device5Vtable: IUnknown, 0x8b4f173b_2fea_4b80_8f58_4307191ab95d {}
}

#[link(name = "d3d12")]
unsafe extern "system" {
    fn D3D12CreateDevice(
        adapter: *const c_void,
        least_level: u32,
        iid: *const crate::sys::com::Guid,
        device: *mut *mut c_void,
    ) -> HResult;
}

#[link(name = "d3d11")]
unsafe extern "system" {
    fn D3D11On12CreateDevice(
        device: *const c_void,
        flags: u32,
        levels: *const u32,
        level_count: u32,
        queues: *const *mut c_void,
        queue_count: u32,
        node_mask: u32,
        made: *mut *mut ID3D11Device,
        context: *mut *mut ID3D11DeviceContext,
        level: *mut u32,
    ) -> HResult;
}

/// The device below the one that a renderer has. Direct3D 12 has a call that removes it.
pub(crate) struct Doomed(Com<ID3D12Device5>);

impl Doomed {
    /// The system takes the device of `renderer` away.
    fn remove(self, renderer: &mut Renderer) {
        self.take_away();
        assert!(renderer.painter.now().unwrap().gpu.is_lost());
    }

    /// The same, for a renderer that a window has.
    pub(crate) fn take_away(self) {
        /// The place of `RemoveDevice` in the table of `d3d12.h`.
        const REMOVE_DEVICE: usize = 58;
        // SAFETY: an object starts with the pointer to its table, which has the call there, with no arguments.
        unsafe {
            let object = self.0.as_ptr();
            let table = *object.cast::<*const *const c_void>();
            let call = *table.add(REMOVE_DEVICE);
            std::mem::transmute::<*const c_void, unsafe extern "system" fn(*mut ID3D12Device5)>(call)(object);
        }
    }
}

/// The turn of a test that removes a device, held until all that it made is dropped.
pub(crate) type Turn = MutexGuard<'static, ()>;

/// Waits for the turn. A process has one device of Direct3D 12 for each adapter, so a
/// test that removes it takes it from every other that has it.
pub(crate) fn turn() -> Turn {
    static TURN: Mutex<()> = Mutex::new(());
    TURN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A renderer on the rasterizer, by way of Direct3D 12, and what removes its device. Nothing else
/// holds the device: a window takes no new buffers while the old ones live.
fn doomed_renderer(_: &Turn) -> (Renderer, Doomed) {
    let (adapter, _) = adapter(&Gpu::new(true).unwrap().device).unwrap();
    let mut context = ptr::null_mut();
    // SAFETY: the adapter is alive, each call writes what it is asked for, and the queues may be none.
    let (below, device, context) = unsafe {
        let below = Com::<ID3D12Device5>::made("D3D12CreateDevice", |out| {
            D3D12CreateDevice(adapter.as_ptr().cast(), FEATURE_LEVEL_11_0, &ID3D12Device5::IID, out.cast())
        })
        .unwrap();
        let device = Com::made("D3D11On12CreateDevice", |out| {
            let (levels, level) = ([FEATURE_LEVEL_11_0], &mut 0);
            let device = below.as_ptr().cast();
            D3D11On12CreateDevice(device, 0, levels.as_ptr(), 1, ptr::null(), 0, 0, out, &mut context, level)
        })
        .unwrap();
        (below, device, Com::from_raw(context).unwrap())
    };
    let gpu = Gpu { device, context, software: true, largest: 16_384 };
    let renderer = Renderer::with(true, Arriving::here(Painter::new(gpu.clone()).unwrap()));
    for atlas in [&renderer.mask, &renderer.colour] {
        atlas.borrow_mut().settle(&gpu);
    }
    (renderer, Doomed(below))
}

/// The same for a window.
pub(crate) fn doomed_renderer_of(hwnd: Hwnd, turn: &Turn) -> (Renderer, Doomed) {
    let (mut renderer, doomed) = doomed_renderer(turn);
    renderer.window = Some(Window { hwnd, size: (0, 0), screen: None, partial: None, glass: false, last: None });
    (renderer, doomed)
}

/// A page with an icon, an image and words of a real font.
fn page_with_letters(renderer: &Renderer) -> Ui {
    let mut ui = Ui::new(Box::new(Text::new(renderer)), size(200., 130.), 1., div().size_full());
    let disc = Icon::from_svg(r#"<svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="9"/></svg>"#).unwrap();
    let disc = ui.add_icon(disc);
    let picture = ui.add_image(Image::new(1, 1, vec![20, 200, 90, 255]).unwrap());
    ui.append(ui.root(), icon(disc).size(40.).absolute().left(10.).top(10.).text_color(rgb(0x3060c0)));
    ui.append(ui.root(), img(picture).absolute().left(100.).top(10.).w(20.).h(20.));
    ui.append(ui.root(), text("Price").absolute().left(10.).top(80.).text_color(rgb(0xc03020)));
    ui.prepare();
    ui
}

/// The pixels of the kept picture.
fn kept(renderer: &mut Renderer) -> Vec<u8> {
    let texture = &renderer.offscreen.as_ref().expect("a kept picture").texture;
    renderer.painter.now().unwrap().gpu.read(texture, [0, 0, texture.width, texture.height]).unwrap()
}

/// Whether the page has the blue of its icon, the green of its image and the red of its words.
fn has_all(pixels: &[u8]) -> bool {
    let has = |main: usize| pixels.chunks(4).any(|p| (0..3).all(|c| c == main || p[c] < p[main].saturating_sub(60)));
    has(0) && has(1) && has(2)
}

#[test]
fn a_frame_that_the_gpu_did_not_draw_is_an_error_and_the_next_is_whole() {
    let turn = turn();
    let (mut renderer, doomed) = doomed_renderer(&turn);
    let mut ui = page_with_letters(&renderer);
    renderer.draw_offscreen(&ui, 200, 130).unwrap();
    let before = kept(&mut renderer);
    assert!(has_all(&before));
    doomed.remove(&mut renderer);
    assert!(renderer.draw_offscreen(&ui, 200, 130).is_err(), "nothing was drawn");
    ui.prepare();
    renderer.draw_offscreen(&ui, 200, 130).unwrap();
    assert!(kept(&mut renderer) == before);
}

#[test]
fn a_window_finds_that_its_device_was_removed_and_shows_all_of_the_page_again() {
    let turn = turn();
    let window = TestWindow::new(200, 130);
    let (mut renderer, doomed) = doomed_renderer_of(window.0, &turn);
    renderer.resize(200, 130).unwrap();
    let mut ui = page_with_letters(&renderer);
    show(&mut renderer, &ui);
    let before = last(&renderer).clone();
    assert!(has_all(&before));
    let told = renderer.lost().expect("this system says so");
    assert_ne!(WaitForSingleObject(told, 0), 0, "it is there");
    doomed.remove(&mut renderer);
    assert_eq!(WaitForSingleObject(told, 2000), 0, "the window's loop hears of it");
    assert!(!renderer.present(&ui).unwrap(), "the frame was not shown");
    ui.prepare();
    show(&mut renderer, &ui);
    assert!(*last(&renderer) == before);
}

#[test]
fn a_window_that_gets_a_new_size_after_its_device_was_removed_goes_on() {
    let turn = turn();
    let window = TestWindow::new(200, 130);
    let (mut renderer, doomed) = doomed_renderer_of(window.0, &turn);
    renderer.resize(200, 130).unwrap();
    let mut ui = page_with_letters(&renderer);
    show(&mut renderer, &ui);
    doomed.remove(&mut renderer);
    window.place(260, 150);
    renderer.resize(260, 150).expect("the renderer has another device");
    ui.set_viewport(size(260., 150.), 1.);
    ui.prepare();
    show(&mut renderer, &ui);
    assert_eq!(last(&renderer).len(), 260 * 150 * 4);
    assert!(has_all(last(&renderer)));
}

#[test]
fn an_atlas_that_got_no_texture_asks_for_the_letters_again() {
    let turn = turn();
    let (mut renderer, doomed) = doomed_renderer(&turn);
    let atlas = renderer.mask.clone();
    assert!(matches!(atlas.borrow_mut().allocate(8, 8), Room::At(..)));
    // A hidden window has none, and the first letter after that makes it.
    atlas.borrow_mut().release();
    doomed.remove(&mut renderer);
    assert_eq!(atlas.borrow_mut().allocate(8, 8), Room::Full, "it would fit, but for the device");
    assert!(!atlas.borrow_mut().take_lost());
    renderer.start_over().unwrap();
    assert!(atlas.borrow_mut().take_lost(), "the letter is to be drawn again");
    assert!(matches!(atlas.borrow_mut().allocate(8, 8), Room::At(..)));
}

#[test]
fn a_window_whose_device_went_while_it_was_hidden_has_all_of_its_letters_when_it_is_shown() {
    let turn = turn();
    let (mut renderer, doomed) = doomed_renderer(&turn);
    let mut ui = page_with_letters(&renderer);
    renderer.draw_offscreen(&ui, 200, 130).unwrap();
    let before = kept(&mut renderer);
    ui.trim_memory(Trim::Hidden);
    renderer.trim(Trim::Hidden);
    doomed.remove(&mut renderer);
    // The letters find no room, and the page goes on without them.
    ui.prepare();
    ui.prepare();
    assert!(renderer.draw_offscreen(&ui, 200, 130).is_err());
    ui.prepare();
    // After letters found no room the page waits a while, and says until when.
    let until = ui.next_wake().expect("the letters are owed");
    ui.advance_to(until);
    ui.prepare();
    renderer.draw_offscreen(&ui, 200, 130).unwrap();
    assert!(kept(&mut renderer) == before);
}

#[test]
fn an_image_that_got_no_texture_is_tried_again_and_one_that_never_has_one_is_not() {
    let turn = turn();
    let (mut renderer, doomed) = doomed_renderer(&turn);
    let gone = renderer.painter.now().unwrap().gpu.clone();
    doomed.remove(&mut renderer);
    let mut ui = Ui::new(Box::new(FakeText::default()), size(10., 10.), 1., div());
    let picture = ui.add_image(Image::new(1, 1, vec![255; 4]).unwrap());
    let empty = ui.add_image(Image::new(0, 1, vec![]).unwrap());
    let mut images = Images::default();
    images.upload(&gone, &ui, picture);
    assert!(images.get(picture).is_none());
    let gpu = Gpu::new(true).unwrap();
    images.upload(&gpu, &ui, picture);
    assert!(images.get(picture).is_some());
    for _ in 0..3 {
        images.upload(&gpu, &ui, empty);
    }
    assert!(images.get(empty).is_none());
    assert_eq!(images.uploads, 2, "each is settled once");
}
