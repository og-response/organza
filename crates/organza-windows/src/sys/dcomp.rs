//! DirectComposition: the tree of pictures that the system's compositor shows in a window. Organza puts one
//! into it, the swap chain of a window that is seen through.
//!
//! The interfaces are those of `dcomp.h`, in its order. A method that C++ overloads has a name of
//! its own here. A pointer to an object that Organza never asks for is a pointer to an [`IUnknown`].

use std::ffi::c_void;

use super::Hwnd;
use super::com::{Guid, HResult, IUnknown, interface};
use super::d3d::IDXGIDevice;

#[link(name = "dcomp", kind = "raw-dylib")]
unsafe extern "system" {
    /// Makes the device that everything else comes from. Nothing is drawn by it, so `dxgi` only says which GPU is near.
    pub fn DCompositionCreateDevice(dxgi: *const IDXGIDevice, id: *const Guid, device: *mut *mut c_void) -> HResult;
}

interface! {
    /// Makes the tree of a window, and gives the compositor what changed in it.
    IDCompositionDevice, IDCompositionDeviceVtable: IUnknown, 0xc37ea93a_e7aa_450d_b16f_9746cb0407f3 {
        fn Commit() -> HResult;
        fn WaitForCommitCompletion() -> HResult;
        fn GetFrameStatistics(statistics: *mut c_void) -> HResult;
        fn CreateTargetForHwnd(hwnd: Hwnd, topmost: i32, target: *mut *mut IDCompositionTarget) -> HResult;
        fn CreateVisual(visual: *mut *mut IDCompositionVisual) -> HResult;
    }
}

interface! {
    /// Where a tree is shown: a window.
    IDCompositionTarget, IDCompositionTargetVtable: IUnknown, 0xeacdd04c_117e_4e17_88f4_d1b12b0e3d89 {
        fn SetRoot(visual: *const IDCompositionVisual) -> HResult;
    }
}

interface! {
    /// A picture in the tree, and where it is.
    IDCompositionVisual, IDCompositionVisualVtable: IUnknown, 0x4d93059d_097b_4651_9a60_f0f25116e2f3 {
        fn SetOffsetXAnimated(animation: *const IUnknown) -> HResult;
        fn SetOffsetX(offset: f32) -> HResult;
        fn SetOffsetYAnimated(animation: *const IUnknown) -> HResult;
        fn SetOffsetY(offset: f32) -> HResult;
        fn SetTransformObject(transform: *const IUnknown) -> HResult;
        fn SetTransform(matrix: *const [f32; 6]) -> HResult;
        fn SetTransformParent(visual: *const IDCompositionVisual) -> HResult;
        fn SetEffect(effect: *const IUnknown) -> HResult;
        fn SetBitmapInterpolationMode(mode: i32) -> HResult;
        fn SetBorderMode(mode: i32) -> HResult;
        fn SetClipObject(clip: *const IUnknown) -> HResult;
        fn SetClip(rect: *const [f32; 4]) -> HResult;
        fn SetContent(content: *const IUnknown) -> HResult;
        fn AddVisual(visual: *const IDCompositionVisual, above: i32, of: *const IDCompositionVisual) -> HResult;
        fn RemoveVisual(visual: *const IDCompositionVisual) -> HResult;
        fn RemoveAllVisuals() -> HResult;
        fn SetCompositeMode(mode: i32) -> HResult;
    }
}
