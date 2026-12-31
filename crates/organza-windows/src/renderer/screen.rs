//! The buffers that a window shows in turn.

use std::cell::Cell;
use std::io;
use std::ptr;

use organza_shell::partial::Copy;

use super::gpu::{Gpu, Loss, Signal, Texture, adapter};
use crate::sys::com::{Com, Failed, HResult, Interface};
use crate::sys::d3d::*;
use crate::sys::dcomp::*;
use crate::sys::{Handle, Hwnd, IUnknown};

/// The buffers of a window that has `ahead` frames wait for the display: one more is shown.
pub fn buffers(ahead: u32) -> u32 {
    ahead + 1
}

/// What became of a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Shown {
    /// The window takes it.
    Yes,
    /// Nothing of the window is seen, so nothing was shown.
    Covered,
}

/// How the buffers get into the window.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Way {
    /// They are the window's own.
    Plain,
    /// The compositor puts them over the window.
    Composed,
    /// The same, and what is behind the window shows through where a buffer has no colour.
    Glass,
}

/// Shows a swap chain over a window, until it is dropped.
struct Composed {
    device: Com<IDCompositionDevice>,
    target: Com<IDCompositionTarget>,
}

impl Composed {
    fn new(gpu: &Gpu, hwnd: Hwnd, chain: &IDXGISwapChain1) -> Result<Composed, Failed> {
        let dxgi = gpu.device.cast::<IDXGIDevice>()?;
        // SAFETY: the device and the window are alive, each call writes the interface that is asked for, and the
        // visual and the target hold what they are given.
        unsafe {
            let device = Com::<IDCompositionDevice>::made("DCompositionCreateDevice", |out| {
                DCompositionCreateDevice(&raw const *dxgi, &IDCompositionDevice::IID, out.cast())
            })?;
            let target = Com::made("CreateTargetForHwnd", |out| device.CreateTargetForHwnd(hwnd, 1, out))?;
            let visual = Com::<IDCompositionVisual>::made("CreateVisual", |out| device.CreateVisual(out))?;
            let content: *const IUnknown = ptr::from_ref(chain).cast();
            visual.SetContent(content).ok("SetContent")?;
            let composed = Composed { device, target };
            composed.show(&raw const *visual)?;
            Ok(composed)
        }
    }

    /// Shows `visual` in the window, or nothing when it is null.
    ///
    /// # Safety
    ///
    /// `visual` is alive or null.
    unsafe fn show(&self, visual: *const IDCompositionVisual) -> Result<(), Failed> {
        // SAFETY: the caller vouches for the visual, and the other call takes nothing.
        unsafe {
            self.target.SetRoot(visual).ok("SetRoot")?;
            self.device.Commit().ok("Commit")
        }
    }
}

impl Drop for Composed {
    fn drop(&mut self) {
        // SAFETY: a target takes no visual. When the call fails, the compositor lets go with the device.
        let _ = unsafe { self.show(ptr::null()) };
    }
}

/// The swap chain of one window.
pub struct Screen {
    /// What shows the swap chain, unless it is the window's own. It goes before the swap chain.
    _composed: Option<Composed>,
    pub way: Way,
    /// What `chain` draws into: the buffer that is not shown. Made on the first frame of a size.
    target: Option<Com<ID3D11RenderTargetView>>,
    chain: Com<IDXGISwapChain2>,
    factory: Com<IDXGIFactory2>,
    /// What the system signals when the window takes a frame.
    ready: Signal,
    loss: Option<Loss>,
    pub size: (u32, u32),
    pub buffers: u32,
    /// Whether the last frame was not shown.
    covered: Cell<bool>,
    /// The colour around a frame that is smaller than the window.
    around: Cell<Option<[f32; 4]>>,
    flags: u32,
}

impl Screen {
    /// The swap chain of `hwnd`, with buffers of `size`, which is not zero. With
    /// `keeps` a buffer has the pixels that it was last drawn with. No more than
    /// `ahead` frames wait for the display.
    pub fn new(gpu: &Gpu, hwnd: Hwnd, size: (u32, u32), keeps: bool, ahead: u32, way: Way) -> io::Result<Screen> {
        let (adapter, _) = adapter(&gpu.device)?;
        // SAFETY: the adapter came from a factory, which is its parent.
        let factory = unsafe {
            Com::<IDXGIFactory2>::made("GetParent", |out| adapter.GetParent(&IDXGIFactory2::IID, out.cast()))
        }?;
        let flags = SWAP_CHAIN_FLAG_FRAME_LATENCY_WAITABLE_OBJECT;
        let desc = SwapChainDesc {
            width: size.0,
            height: size.1,
            format: FORMAT_B8G8R8A8_UNORM,
            stereo: 0,
            samples: ONE_SAMPLE,
            usage: USAGE_RENDER_TARGET_OUTPUT,
            buffers: buffers(ahead),
            scaling: if way == Way::Plain { SCALING_NONE } else { SCALING_STRETCH },
            effect: if keeps { SWAP_EFFECT_FLIP_SEQUENTIAL } else { SWAP_EFFECT_FLIP_DISCARD },
            alpha: if way == Way::Glass { ALPHA_MODE_PREMULTIPLIED } else { ALPHA_MODE_IGNORE },
            flags,
        };
        let device: *const _ = &raw const **gpu.device;
        // SAFETY: the device and the window are alive, and the description is whole.
        let chain = unsafe {
            if way == Way::Plain {
                Com::made("CreateSwapChainForHwnd", |out| {
                    factory.CreateSwapChainForHwnd(device, hwnd, &desc, ptr::null(), ptr::null_mut(), out)
                })
            } else {
                Com::made("CreateSwapChainForComposition", |out| {
                    factory.CreateSwapChainForComposition(device, &desc, ptr::null_mut(), out)
                })
            }
        }?;
        let composed = if way == Way::Plain { None } else { Some(Composed::new(gpu, hwnd, &chain)?) };
        let chain = chain.cast::<IDXGISwapChain2>()?;
        // SAFETY: the swap chain was made with the flag that both calls need, and the second gives a handle to close.
        let ready = unsafe {
            chain.SetMaximumFrameLatency(ahead).ok("SetMaximumFrameLatency")?;
            factory.MakeWindowAssociation(hwnd, MWA_NO_WINDOW_CHANGES).ok("MakeWindowAssociation")?;
            Signal(chain.GetFrameLatencyWaitableObject())
        };
        let (loss, covered, around) = (gpu.loss(), Cell::new(false), Cell::new(None));
        Ok(Screen {
            _composed: composed,
            way,
            target: None,
            chain,
            factory,
            ready,
            loss,
            size,
            buffers: buffers(ahead),
            covered,
            around,
            flags,
        })
    }

    /// What is signalled when the window takes another frame.
    pub fn ready(&self) -> Handle {
        self.ready.0
    }

    /// What is signalled when the device of the buffers is lost.
    pub fn lost(&self) -> Option<Handle> {
        self.loss.as_ref().map(Loss::event)
    }

    /// Whether the system has the adapters that it had when the swap chain was made.
    pub fn is_current(&self) -> bool {
        // SAFETY: the call takes nothing.
        unsafe { self.factory.IsCurrent() != 0 }
    }

    /// Gives the buffers another size, which is not zero.
    pub fn resize(&mut self, size: (u32, u32)) -> Result<(), Failed> {
        if size == self.size {
            return Ok(());
        }
        self.target = None;
        // SAFETY: a frame leaves no target bound, so that nothing holds a buffer when the swap chain drops them.
        // The other arguments are those it was made with.
        unsafe { self.chain.ResizeBuffers(self.buffers, size.0, size.1, FORMAT_B8G8R8A8_UNORM, self.flags) }
            .ok("ResizeBuffers")?;
        self.size = size;
        Ok(())
    }

    /// The buffer to draw the next frame into. It is the same view for every frame of a size.
    pub fn target(&mut self, gpu: &Gpu) -> io::Result<Com<ID3D11RenderTargetView>> {
        if let Some(target) = &self.target {
            return Ok(target.clone());
        }
        let target = gpu.target_of(&self.buffer(0)?)?;
        self.target = Some(target.clone());
        Ok(target)
    }

    /// A buffer: the first is always the one to draw next, and the last the one of the last frame.
    pub fn buffer(&self, index: u32) -> Result<Com<ID3D11Texture2D>, Failed> {
        // SAFETY: a swap chain has as many buffers as it was made with, with the interface that is asked for.
        unsafe {
            Com::made("GetBuffer", |out: *mut *mut ID3D11Texture2D| {
                self.chain.GetBuffer(index, &ID3D11Texture2D::IID, out.cast())
            })
        }
    }

    /// Gives the buffer to draw next what `copies` say that the buffer of the last frame has.
    pub fn take_from_last(&self, gpu: &Gpu, copies: &[Copy]) -> Result<(), Failed> {
        if copies.is_empty() {
            return Ok(());
        }
        let [next, last] = [0, self.buffers - 1].map(|index| self.buffer(index).map(Texture::of_window));
        let (next, last) = (next?, last?);
        for &Copy { to, from } in copies {
            let [x, y, left, top, w, h] = [to.0, to.1, from.0, from.1, to.2, to.3].map(|v| v as usize);
            gpu.copy(&last, [left, top, w, h], &next, [x, y]);
        }
        Ok(())
    }

    /// Whether a frame would be shown. Only asks the system when the last one was not.
    pub fn is_seen(&self) -> Result<bool, Failed> {
        if self.covered.get() {
            // SAFETY: the flag makes the call show nothing.
            let answer = unsafe { self.chain.Present(0, PRESENT_TEST) };
            answer.ok("Present")?;
            self.covered.set(answer == STATUS_OCCLUDED);
        }
        Ok(!self.covered.get())
    }

    /// Shows what was drawn at the next refresh of the display. `changed` is what
    /// differs from the last frame shown, and is empty when anything may.
    ///
    /// The system may show the window with a new size before it has the frame of that size.
    /// What the last frame does not reach has the colour `around` then, and would be black without it. Composed
    /// buffers have none: the glass is there, or nothing until the next frame.
    pub fn show(&self, changed: &[Rect], around: [f32; 4]) -> Result<Shown, Failed> {
        // The buffers take a colour out of range as the nearest one, and this call takes none.
        let around = around.map(|part| part.clamp(0., 1.));
        if self.way == Way::Plain && self.around.replace(Some(around)) != Some(around) {
            // SAFETY: the call reads four numbers. The next frame brings the colour with it.
            unsafe { self.chain.SetBackgroundColor(&around) }.ok("SetBackgroundColor")?;
        }
        let answer = self.present(changed);
        answer.ok("Present")?;
        self.covered.set(answer == STATUS_OCCLUDED);
        Ok(if self.covered.get() { Shown::Covered } else { Shown::Yes })
    }

    fn present(&self, changed: &[Rect]) -> HResult {
        let parameters = PresentParameters {
            dirty_count: changed.len() as u32,
            dirty: if changed.is_empty() { ptr::null() } else { changed.as_ptr() },
            scrolled: ptr::null(),
            scrolled_by: ptr::null(),
        };
        // SAFETY: the rectangles are as many as said, and lie in the buffer.
        unsafe { self.chain.Present1(1, 0, &parameters) }
    }
}
