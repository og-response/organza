//! Windows, messages, input, the clipboard, and drag and drop.
//!
//! The names are the system's, so that its documentation is one search away.
//! A function is `safe` when it is sound with any arguments: it takes numbers,
//! handles, and references. The system checks a handle, and answers a wrong one
//! with an error. A function that takes a raw pointer, or gives an object away,
//! is unsafe.
#![allow(clippy::upper_case_acronyms)]

use std::ffi::c_void;

use super::com::HResult;
use super::{Handle, Hwnd};

/// What handles a window's messages: the window, the message, and its two arguments.
pub(crate) type WindowProcedure = unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize;

// Structs, with the fields in the order of the system's headers.

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct POINT {
    pub x: i32,
    pub y: i32,
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct RECT {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl RECT {
    pub fn width(&self) -> i32 {
        self.right - self.left
    }

    pub fn height(&self) -> i32 {
        self.bottom - self.top
    }
}

#[repr(C)]
pub(crate) struct WNDCLASSEXW {
    pub size: u32,
    pub style: u32,
    pub procedure: WindowProcedure,
    pub class_extra: i32,
    pub window_extra: i32,
    pub instance: Handle,
    pub icon: Handle,
    pub cursor: Handle,
    pub background: Handle,
    pub menu: *const u16,
    pub name: *const u16,
    pub small_icon: Handle,
}

#[repr(C)]
pub(crate) struct CREATESTRUCTW {
    pub params: *mut c_void,
    pub instance: Handle,
    pub menu: Handle,
    pub parent: Hwnd,
    pub height: i32,
    pub width: i32,
    pub y: i32,
    pub x: i32,
    pub style: i32,
    pub name: *const u16,
    pub class: *const u16,
    pub ex_style: u32,
}

#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct MSG {
    pub window: Hwnd,
    pub message: u32,
    pub w: usize,
    pub l: isize,
    pub time: u32,
    pub point: POINT,
}

impl Default for MSG {
    fn default() -> MSG {
        MSG { window: std::ptr::null_mut(), message: 0, w: 0, l: 0, time: 0, point: POINT::default() }
    }
}

#[repr(C)]
pub(crate) struct MINMAXINFO {
    pub reserved: POINT,
    pub max_size: POINT,
    pub max_position: POINT,
    pub min_track: POINT,
    pub max_track: POINT,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct MONITORINFO {
    pub size: u32,
    pub monitor: RECT,
    /// The monitor without the taskbar.
    pub work: RECT,
    pub flags: u32,
}

#[repr(C)]
pub(crate) struct APPBARDATA {
    pub size: u32,
    pub window: Hwnd,
    pub message: u32,
    pub edge: u32,
    pub rect: RECT,
    pub argument: isize,
}

#[repr(C)]
pub(crate) struct MARGINS {
    pub left: i32,
    pub right: i32,
    pub top: i32,
    pub bottom: i32,
}

// Window styles.
pub(crate) const WS_OVERLAPPEDWINDOW: u32 = 0x00cf_0000;
pub(crate) const WS_MAXIMIZE: u32 = 0x0100_0000;
pub(crate) const WS_EX_APPWINDOW: u32 = 0x0004_0000;
pub(crate) const WS_EX_NOREDIRECTIONBITMAP: u32 = 0x0020_0000;
pub(crate) const CW_USEDEFAULT: i32 = i32::MIN;
pub(crate) const GWLP_USERDATA: i32 = -21;

// Ways to show a window, and to move it.
pub(crate) const SW_SHOWMAXIMIZED: i32 = 3;
pub(crate) const SW_SHOW: i32 = 5;
pub(crate) const SW_MINIMIZE: i32 = 6;
pub(crate) const SW_SHOWNA: i32 = 8;
pub(crate) const SW_RESTORE: i32 = 9;
pub(crate) const SWP_NOMOVE: u32 = 0x0002;
pub(crate) const SWP_NOZORDER: u32 = 0x0004;
pub(crate) const SWP_NOACTIVATE: u32 = 0x0010;

// Messages.
pub(crate) const WM_DESTROY: u32 = 0x0002;
pub(crate) const WM_SIZE: u32 = 0x0005;
pub(crate) const WM_PAINT: u32 = 0x000f;
pub(crate) const WM_CLOSE: u32 = 0x0010;
pub(crate) const WM_ERASEBKGND: u32 = 0x0014;
pub(crate) const WM_ENDSESSION: u32 = 0x0016;
pub(crate) const WM_GETMINMAXINFO: u32 = 0x0024;
pub(crate) const WM_NCCREATE: u32 = 0x0081;
pub(crate) const WM_NCDESTROY: u32 = 0x0082;
pub(crate) const WM_NCCALCSIZE: u32 = 0x0083;
pub(crate) const WM_NCACTIVATE: u32 = 0x0086;
pub(crate) const WM_DPICHANGED: u32 = 0x02e0;
pub(crate) const WM_GETDPISCALEDSIZE: u32 = 0x02e4;
/// The first message that a window class has for itself.
pub(crate) const WM_APP: u32 = 0x8000;

pub(crate) const PM_REMOVE: u32 = 1;

// Waiting.
pub(crate) const INFINITE: u32 = u32::MAX;
pub(crate) const QS_ALLINPUT: u32 = 0x04ff;
pub(crate) const MWMO_INPUTAVAILABLE: u32 = 0x0004;
pub(crate) const WAIT_OBJECT_0: u32 = 0;
pub(crate) const CREATE_WAITABLE_TIMER_HIGH_RESOLUTION: u32 = 0x0002;
pub(crate) const TIMER_ALL_ACCESS: u32 = 0x001f_0003;

// The screen, and the system's look.
pub(crate) const MONITOR_DEFAULTTOPRIMARY: u32 = 1;
pub(crate) const MONITOR_DEFAULTTONEAREST: u32 = 2;
pub(crate) const MDT_EFFECTIVE_DPI: u32 = 0;
/// `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2`.
pub(crate) const PER_MONITOR_AWARE_V2: isize = -4;
pub(crate) const ABM_GETAUTOHIDEBAREX: u32 = 0x000b;

#[allow(non_snake_case)]
#[link(name = "user32", kind = "raw-dylib")]
unsafe extern "system" {
    pub(crate) fn RegisterClassExW(class: *const WNDCLASSEXW) -> u16;
    pub(crate) fn CreateWindowExW(
        ex_style: u32,
        class: *const u16,
        title: *const u16,
        style: u32,
        x: i32,
        y: i32,
        width: i32,
        height: i32,
        parent: Hwnd,
        menu: Handle,
        instance: Handle,
        param: *const c_void,
    ) -> Hwnd;
    pub(crate) safe fn DestroyWindow(window: Hwnd) -> i32;
    pub(crate) fn DefWindowProcW(window: Hwnd, message: u32, w: usize, l: isize) -> isize;
    #[cfg_attr(target_pointer_width = "32", link_name = "GetWindowLongW")]
    pub(crate) safe fn GetWindowLongPtrW(window: Hwnd, index: i32) -> isize;
    #[cfg_attr(target_pointer_width = "32", link_name = "SetWindowLongW")]
    pub(crate) fn SetWindowLongPtrW(window: Hwnd, index: i32, value: isize) -> isize;

    pub(crate) safe fn ShowWindow(window: Hwnd, how: i32) -> i32;
    pub(crate) safe fn IsIconic(window: Hwnd) -> i32;
    pub(crate) safe fn IsZoomed(window: Hwnd) -> i32;
    pub(crate) safe fn SetWindowPos(window: Hwnd, after: Hwnd, x: i32, y: i32, w: i32, h: i32, flags: u32) -> i32;
    pub(crate) safe fn GetClientRect(window: Hwnd, rect: &mut RECT) -> i32;
    pub(crate) safe fn GetUpdateRect(window: Hwnd, rect: Option<&mut RECT>, erase: i32) -> i32;

    pub(crate) safe fn SetProcessDpiAwarenessContext(context: isize) -> i32;
    pub(crate) safe fn GetDpiForWindow(window: Hwnd) -> u32;
    pub(crate) safe fn AdjustWindowRectExForDpi(rect: &mut RECT, style: u32, menu: i32, ex: u32, dpi: u32) -> i32;
    pub(crate) safe fn MonitorFromWindow(window: Hwnd, otherwise: u32) -> Handle;
    pub(crate) safe fn MonitorFromRect(rect: &RECT, otherwise: u32) -> Handle;
    pub(crate) safe fn GetMonitorInfoW(monitor: Handle, info: &mut MONITORINFO) -> i32;

    pub(crate) safe fn PeekMessageW(message: &mut MSG, window: Hwnd, first: u32, last: u32, remove: u32) -> i32;
    pub(crate) safe fn TranslateMessage(message: &MSG) -> i32;
    pub(crate) fn DispatchMessageW(message: *const MSG) -> isize;
    pub(crate) fn PostMessageW(window: Hwnd, message: u32, w: usize, l: isize) -> i32;
    pub(crate) fn MsgWaitForMultipleObjectsEx(
        count: u32,
        handles: *const Handle,
        milliseconds: u32,
        wake: u32,
        flags: u32,
    ) -> u32;

}

#[allow(non_snake_case)]
#[link(name = "kernel32", kind = "raw-dylib")]
unsafe extern "system" {
    pub(crate) fn GetModuleHandleW(name: *const u16) -> Handle;
    pub(crate) fn CreateWaitableTimerExW(security: *const c_void, name: *const u16, flags: u32, access: u32) -> Handle;
    pub(crate) fn SetWaitableTimer(
        timer: Handle,
        due: *const i64,
        period: i32,
        routine: *const c_void,
        argument: *const c_void,
        resume: i32,
    ) -> i32;
    pub(crate) safe fn WaitForSingleObject(object: Handle, milliseconds: u32) -> u32;
}

#[allow(non_snake_case)]
#[link(name = "dwmapi", kind = "raw-dylib")]
unsafe extern "system" {
    pub(crate) safe fn DwmExtendFrameIntoClientArea(window: Hwnd, margins: &MARGINS) -> HResult;
}

#[allow(non_snake_case)]
#[link(name = "shcore", kind = "raw-dylib")]
unsafe extern "system" {
    pub(crate) safe fn GetDpiForMonitor(monitor: Handle, kind: u32, x: &mut u32, y: &mut u32) -> HResult;
}

#[allow(non_snake_case)]
#[link(name = "shell32", kind = "raw-dylib")]
unsafe extern "system" {
    pub(crate) safe fn SHAppBarMessage(message: u32, data: &mut APPBARDATA) -> usize;
}

/// `text` as the system reads it: UTF-16 that ends with a zero.
pub(crate) fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}
