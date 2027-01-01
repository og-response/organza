//! Windows, messages, input, the clipboard, and drag and drop.
//!
//! The names are the system's, so that its documentation is one search away.
//! A function is `safe` when it is sound with any arguments: it takes numbers,
//! handles, and references. The system checks a handle, and answers a wrong one
//! with an error. A function that takes a raw pointer, or gives an object away,
//! is unsafe.
#![allow(clippy::upper_case_acronyms)]

use std::ffi::c_void;

use super::com::{Guid, HResult, IUnknown, interface};
pub(crate) use super::library::wide;
use super::{Handle, Hwnd};

/// What handles a window's messages: the window, the message, and its two arguments.
pub(crate) type WindowProcedure = unsafe extern "system" fn(Hwnd, u32, usize, isize) -> isize;

/// What an event hook calls: the hook, the event, the window, the object, its child, the thread and the time.
pub(crate) type EventProcedure = unsafe extern "system" fn(Handle, u32, Hwnd, i32, i32, u32, u32);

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

/// The same with the name by which other functions know the monitor.
#[repr(C)]
#[derive(Clone, Copy)]
pub(crate) struct MONITORINFOEXW {
    pub info: MONITORINFO,
    pub name: [u16; 32],
}

/// How a display is set. Only what is read here has a name.
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub(crate) struct DEVMODEW {
    pub device: [u16; 32],
    pub versions: [u16; 2],
    pub size: u16,
    pub driver_extra: u16,
    pub fields: u32,
    pub place: [u32; 4],
    pub printer: [u16; 5],
    pub form: [u16; 32],
    pub inch: u16,
    pub bits: u32,
    pub pixels: [u32; 2],
    pub flags: u32,
    pub frequency: u32,
    pub rest: [u32; 8],
}

#[repr(C)]
pub(crate) struct TRACKMOUSEEVENT {
    pub size: u32,
    pub flags: u32,
    pub window: Hwnd,
    pub hover: u32,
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

/// What the taskbar shows for an icon beside the clock.
#[repr(C)]
pub(crate) struct NOTIFYICONDATAW {
    pub size: u32,
    pub window: Hwnd,
    pub number: u32,
    pub flags: u32,
    pub message: u32,
    pub icon: Handle,
    pub tip: [u16; 128],
    pub state: u32,
    pub state_mask: u32,
    pub text: [u16; 256],
    pub version: u32,
    pub title: [u16; 64],
    pub kind: u32,
    pub item: Guid,
    pub balloon_icon: Handle,
}

impl NOTIFYICONDATAW {
    pub const EMPTY: NOTIFYICONDATAW = NOTIFYICONDATAW {
        size: 0,
        window: std::ptr::null_mut(),
        number: 0,
        flags: 0,
        message: 0,
        icon: std::ptr::null_mut(),
        tip: [0; 128],
        state: 0,
        state_mask: 0,
        text: [0; 256],
        version: 0,
        title: [0; 64],
        kind: 0,
        item: Guid::new(0),
        balloon_icon: std::ptr::null_mut(),
    };
}

#[repr(C)]
pub(crate) struct CANDIDATEFORM {
    pub index: u32,
    pub style: u32,
    pub at: POINT,
    pub area: RECT,
}

#[repr(C)]
pub(crate) struct COMPOSITIONFORM {
    pub style: u32,
    pub at: POINT,
    pub area: RECT,
}

#[repr(C)]
pub(crate) struct MARGINS {
    pub left: i32,
    pub right: i32,
    pub top: i32,
    pub bottom: i32,
}

#[repr(C)]
pub(crate) struct HIGHCONTRASTW {
    pub size: u32,
    pub flags: u32,
    pub scheme: *mut u16,
}

/// The kind of data asked of a data object.
#[repr(C)]
#[allow(missing_docs)]
pub struct FORMATETC {
    pub format: u16,
    pub device: *mut c_void,
    pub aspect: u32,
    pub index: i32,
    pub medium: u32,
}

/// The data that a data object gave. `ReleaseStgMedium` frees it.
#[repr(C)]
#[allow(missing_docs)]
pub struct STGMEDIUM {
    pub medium: u32,
    pub handle: *mut c_void,
    pub owner: *mut IUnknown,
}

/// A point of the screen, as drag and drop gives it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
#[allow(missing_docs)]
pub struct POINTL {
    pub x: i32,
    pub y: i32,
}

interface! {
    /// What is dragged, or was copied, in each of its formats.
    IDataObject, IDataObjectVtable: IUnknown, 0x0000010e_0000_0000_c000_000000000046 {
        fn GetData(format: *const FORMATETC, medium: *mut STGMEDIUM) -> HResult;
        fn GetDataHere(format: *const FORMATETC, medium: *mut STGMEDIUM) -> HResult;
        fn QueryGetData(format: *const FORMATETC) -> HResult;
        fn GetCanonicalFormatEtc(format: *const FORMATETC, out: *mut FORMATETC) -> HResult;
        fn SetData(format: *const FORMATETC, medium: *const STGMEDIUM, release: i32) -> HResult;
        fn EnumFormatEtc(direction: u32, formats: *mut *mut c_void) -> HResult;
        fn DAdvise(format: *const FORMATETC, flags: u32, sink: *mut c_void, connection: *mut u32) -> HResult;
        fn DUnadvise(connection: u32) -> HResult;
        fn EnumDAdvise(advises: *mut *mut c_void) -> HResult;
    }
}

interface! {
    /// What a window has registered to take what is dragged over it.
    IDropTarget, IDropTargetVtable: IUnknown, 0x00000122_0000_0000_c000_000000000046 {
        fn DragEnter(data: *const IDataObject, keys: u32, at: POINTL, effect: *mut u32) -> HResult;
        fn DragOver(keys: u32, at: POINTL, effect: *mut u32) -> HResult;
        fn DragLeave() -> HResult;
        fn Drop(data: *const IDataObject, keys: u32, at: POINTL, effect: *mut u32) -> HResult;
    }
}

// Window styles.
pub(crate) const WS_OVERLAPPEDWINDOW: u32 = 0x00cf_0000;
pub(crate) const WS_MAXIMIZE: u32 = 0x0100_0000;
pub(crate) const WS_EX_APPWINDOW: u32 = 0x0004_0000;
pub(crate) const WS_EX_NOREDIRECTIONBITMAP: u32 = 0x0020_0000;
pub(crate) const WS_EX_TRANSPARENT: u32 = 0x0000_0020;
pub(crate) const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
pub(crate) const WS_EX_LAYERED: u32 = 0x0008_0000;
pub(crate) const CW_USEDEFAULT: i32 = i32::MIN;
pub(crate) const GWLP_USERDATA: i32 = -21;
pub(crate) const GWL_EXSTYLE: i32 = -20;
pub(crate) const GW_HWNDPREV: u32 = 3;

// Ways to show a window, and to move it.
pub(crate) const SW_SHOWMAXIMIZED: i32 = 3;
pub(crate) const SW_SHOW: i32 = 5;
pub(crate) const SW_HIDE: i32 = 0;
pub(crate) const SW_MINIMIZE: i32 = 6;
pub(crate) const SW_SHOWNA: i32 = 8;
pub(crate) const SW_RESTORE: i32 = 9;
pub(crate) const SWP_NOMOVE: u32 = 0x0002;
pub(crate) const SWP_NOZORDER: u32 = 0x0004;
pub(crate) const SWP_NOACTIVATE: u32 = 0x0010;
pub(crate) const RDW_INTERNALPAINT: u32 = 0x0002;

// Messages.
pub(crate) const WM_DESTROY: u32 = 0x0002;
pub(crate) const WM_SIZE: u32 = 0x0005;
pub(crate) const WM_SETFOCUS: u32 = 0x0007;
pub(crate) const WM_KILLFOCUS: u32 = 0x0008;
pub(crate) const WM_PAINT: u32 = 0x000f;
pub(crate) const WM_CLOSE: u32 = 0x0010;
pub(crate) const WM_ERASEBKGND: u32 = 0x0014;
pub(crate) const WM_ENDSESSION: u32 = 0x0016;
pub(crate) const WM_SHOWWINDOW: u32 = 0x0018;
pub(crate) const WM_SETTINGCHANGE: u32 = 0x001a;
pub(crate) const WM_CANCELMODE: u32 = 0x001f;
pub(crate) const WM_SETCURSOR: u32 = 0x0020;
pub(crate) const WM_GETMINMAXINFO: u32 = 0x0024;
pub(crate) const WM_WINDOWPOSCHANGED: u32 = 0x0047;
pub(crate) const WM_SETICON: u32 = 0x0080;
pub(crate) const WM_NCCREATE: u32 = 0x0081;
pub(crate) const WM_GETOBJECT: u32 = 0x003d;
pub(crate) const WM_DISPLAYCHANGE: u32 = 0x007e;
pub(crate) const WM_NCDESTROY: u32 = 0x0082;
pub(crate) const WM_NCCALCSIZE: u32 = 0x0083;
pub(crate) const WM_NCHITTEST: u32 = 0x0084;
pub(crate) const WM_NCACTIVATE: u32 = 0x0086;
pub(crate) const WM_NCMOUSEMOVE: u32 = 0x00a0;
pub(crate) const WM_NCLBUTTONDOWN: u32 = 0x00a1;
pub(crate) const WM_NCLBUTTONDBLCLK: u32 = 0x00a3;
pub(crate) const WM_NCRBUTTONDOWN: u32 = 0x00a4;
pub(crate) const WM_KEYDOWN: u32 = 0x0100;
pub(crate) const WM_KEYUP: u32 = 0x0101;
pub(crate) const WM_CHAR: u32 = 0x0102;
pub(crate) const WM_DEADCHAR: u32 = 0x0103;
pub(crate) const WM_SYSKEYDOWN: u32 = 0x0104;
pub(crate) const WM_SYSKEYUP: u32 = 0x0105;
pub(crate) const WM_SYSCHAR: u32 = 0x0106;
pub(crate) const WM_SYSDEADCHAR: u32 = 0x0107;
pub(crate) const WM_IME_STARTCOMPOSITION: u32 = 0x010d;
pub(crate) const WM_IME_ENDCOMPOSITION: u32 = 0x010e;
pub(crate) const WM_IME_COMPOSITION: u32 = 0x010f;
pub(crate) const WM_SYSCOMMAND: u32 = 0x0112;
pub(crate) const WM_TIMER: u32 = 0x0113;
pub(crate) const WM_MENUCHAR: u32 = 0x0120;
pub(crate) const WM_ENTERIDLE: u32 = 0x0121;
pub(crate) const WM_MOUSEMOVE: u32 = 0x0200;
pub(crate) const WM_LBUTTONDOWN: u32 = 0x0201;
pub(crate) const WM_LBUTTONUP: u32 = 0x0202;
pub(crate) const WM_RBUTTONDOWN: u32 = 0x0204;
pub(crate) const WM_MBUTTONDOWN: u32 = 0x0207;
pub(crate) const WM_XBUTTONDOWN: u32 = 0x020b;
pub(crate) const WM_MOUSEWHEEL: u32 = 0x020a;
pub(crate) const WM_MOUSEHWHEEL: u32 = 0x020e;
pub(crate) const WM_ENTERMENULOOP: u32 = 0x0211;
pub(crate) const WM_EXITMENULOOP: u32 = 0x0212;
pub(crate) const WM_IME_SETCONTEXT: u32 = 0x0281;
pub(crate) const WM_NCMOUSELEAVE: u32 = 0x02a2;
pub(crate) const WM_MOUSELEAVE: u32 = 0x02a3;
pub(crate) const WM_DPICHANGED: u32 = 0x02e0;
pub(crate) const WM_GETDPISCALEDSIZE: u32 = 0x02e4;
/// Shows the menu of the window at a point of the screen, as the taskbar asks for it. The headers do not
/// name it, and every Windows has it.
pub(crate) const WM_POPUPSYSTEMMENU: u32 = 0x0313;
/// The first message that a window class has for itself.
pub(crate) const WM_APP: u32 = 0x8000;

pub(crate) const WM_GETICON: u32 = 0x007f;
pub(crate) const NIN_BALLOONHIDE: u32 = 0x0403;
pub(crate) const NIN_BALLOONTIMEOUT: u32 = 0x0404;
pub(crate) const NIN_BALLOONUSERCLICK: u32 = 0x0405;
pub(crate) const NIM_ADD: u32 = 0;
pub(crate) const NIM_MODIFY: u32 = 1;
pub(crate) const NIM_DELETE: u32 = 2;
pub(crate) const NIF_MESSAGE: u32 = 0x01;
pub(crate) const NIF_ICON: u32 = 0x02;
pub(crate) const NIF_TIP: u32 = 0x04;
pub(crate) const NIF_INFO: u32 = 0x10;
pub(crate) const NIIF_USER: u32 = 0x04;
pub(crate) const NIIF_LARGE_ICON: u32 = 0x20;
pub(crate) const NIIF_RESPECT_QUIET_TIME: u32 = 0x80;
pub(crate) const IDI_APPLICATION: usize = 32512;
pub(crate) const ICON_SMALL: usize = 0;
pub(crate) const ICON_BIG: usize = 1;
pub(crate) const MNC_CLOSE: isize = 1;
pub(crate) const MK_LBUTTON: usize = 1;
pub(crate) const WHEEL_DELTA: f32 = 120.;
pub(crate) const PM_NOREMOVE: u32 = 0;
pub(crate) const PM_REMOVE: u32 = 1;
/// The window of the desktop that a window belongs to.
pub(crate) const GA_ROOT: u32 = 2;

// Places in a window.
pub(crate) const HTCLIENT: u16 = 1;
pub(crate) const HTCAPTION: u16 = 2;
pub(crate) const HTMAXBUTTON: u16 = 9;
pub(crate) const HTLEFT: u16 = 10;
pub(crate) const HTRIGHT: u16 = 11;
pub(crate) const HTTOP: u16 = 12;
pub(crate) const HTTOPLEFT: u16 = 13;
pub(crate) const HTTOPRIGHT: u16 = 14;
pub(crate) const HTBOTTOM: u16 = 15;
pub(crate) const HTBOTTOMLEFT: u16 = 16;
pub(crate) const HTBOTTOMRIGHT: u16 = 17;

// The system's cursors, by their numbers.
pub(crate) const IDC_ARROW: u16 = 32512;
pub(crate) const IDC_IBEAM: u16 = 32513;
pub(crate) const IDC_WAIT: u16 = 32514;
pub(crate) const IDC_CROSS: u16 = 32515;
pub(crate) const IDC_SIZENWSE: u16 = 32642;
pub(crate) const IDC_SIZENESW: u16 = 32643;
pub(crate) const IDC_SIZEWE: u16 = 32644;
pub(crate) const IDC_SIZENS: u16 = 32645;
pub(crate) const IDC_SIZEALL: u16 = 32646;
pub(crate) const IDC_NO: u16 = 32648;
pub(crate) const IDC_HAND: u16 = 32649;
pub(crate) const IDC_APPSTARTING: u16 = 32650;
pub(crate) const IDC_HELP: u16 = 32651;

// Keys.
pub(crate) const VK_BACK: u16 = 0x08;
pub(crate) const VK_TAB: u16 = 0x09;
pub(crate) const VK_RETURN: u16 = 0x0d;
pub(crate) const VK_SHIFT: u16 = 0x10;
pub(crate) const VK_CONTROL: u16 = 0x11;
pub(crate) const VK_MENU: u16 = 0x12;
pub(crate) const VK_ESCAPE: u16 = 0x1b;
pub(crate) const VK_SPACE: u16 = 0x20;
pub(crate) const VK_PRIOR: u16 = 0x21;
pub(crate) const VK_NEXT: u16 = 0x22;
pub(crate) const VK_END: u16 = 0x23;
pub(crate) const VK_HOME: u16 = 0x24;
pub(crate) const VK_LEFT: u16 = 0x25;
pub(crate) const VK_UP: u16 = 0x26;
pub(crate) const VK_RIGHT: u16 = 0x27;
pub(crate) const VK_DOWN: u16 = 0x28;
pub(crate) const VK_INSERT: u16 = 0x2d;
pub(crate) const VK_DELETE: u16 = 0x2e;
pub(crate) const VK_F1: u16 = 0x70;
pub(crate) const VK_F10: u16 = 0x79;
pub(crate) const VK_F12: u16 = 0x7b;
pub(crate) const VK_LCONTROL: u16 = 0xa2;
pub(crate) const VK_RCONTROL: u16 = 0xa3;
pub(crate) const VK_LMENU: u16 = 0xa4;
pub(crate) const VK_RMENU: u16 = 0xa5;
pub(crate) const VK_OEM_102: u16 = 0xe2;
/// A key that the input method took.
pub(crate) const VK_PROCESSKEY: u16 = 0xe5;
/// Turns a key's virtual code into its place on the keyboard.
pub(crate) const MAPVK_VK_TO_VSC: u32 = 0;

// The input method.
pub(crate) const GCS_COMPSTR: u32 = 0x0008;
pub(crate) const GCS_COMPATTR: u32 = 0x0010;
pub(crate) const GCS_CURSORPOS: u32 = 0x0080;
pub(crate) const GCS_RESULTSTR: u32 = 0x0800;
pub(crate) const ATTR_TARGET_CONVERTED: u8 = 1;
pub(crate) const ATTR_TARGET_NOTCONVERTED: u8 = 3;
pub(crate) const ISC_SHOWUICOMPOSITIONWINDOW: isize = 0x8000_0000;
pub(crate) const CFS_POINT: u32 = 0x0002;
pub(crate) const CFS_EXCLUDE: u32 = 0x0080;
pub(crate) const NI_COMPOSITIONSTR: u32 = 0x0015;
pub(crate) const CPS_CANCEL: u32 = 0x0004;
/// The window gets the input method back that it had from the start.
pub(crate) const IACE_DEFAULT: u32 = 0x0010;

// Memory, the clipboard, and drag and drop.
pub(crate) const GMEM_MOVEABLE: u32 = 0x0002;
pub(crate) const CF_DIB: u16 = 8;
pub(crate) const CF_UNICODETEXT: u16 = 13;
pub(crate) const CF_HDROP: u16 = 15;
pub(crate) const DVASPECT_CONTENT: u32 = 1;
pub(crate) const TYMED_HGLOBAL: u32 = 1;
pub(crate) const DROPEFFECT_NONE: u32 = 0;
pub(crate) const DROPEFFECT_COPY: u32 = 1;
pub(crate) const DROPEFFECT_LINK: u32 = 4;

// Waiting.
pub(crate) const INFINITE: u32 = u32::MAX;
pub(crate) const QS_TIMER: u32 = 0x0010;
pub(crate) const QS_ALLINPUT: u32 = 0x04ff;
pub(crate) const MWMO_INPUTAVAILABLE: u32 = 0x0004;
pub(crate) const WAIT_OBJECT_0: u32 = 0;
pub(crate) const CREATE_WAITABLE_TIMER_HIGH_RESOLUTION: u32 = 0x0002;
pub(crate) const TIMER_ALL_ACCESS: u32 = 0x001f_0003;

// The screen, and the system's look.
pub(crate) const ENUM_CURRENT_SETTINGS: u32 = u32::MAX;
pub(crate) const MONITOR_DEFAULTTOPRIMARY: u32 = 1;
pub(crate) const MONITOR_DEFAULTTONEAREST: u32 = 2;
pub(crate) const MDT_EFFECTIVE_DPI: u32 = 0;
/// `DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2`.
pub(crate) const PER_MONITOR_AWARE_V2: isize = -4;
pub(crate) const ABM_GETAUTOHIDEBAREX: u32 = 0x000b;
pub(crate) const DWMWA_EXTENDED_FRAME_BOUNDS: u32 = 9;
pub(crate) const DWMWA_CLOAKED: u32 = 14;
pub(crate) const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
/// The number that dark mode had before Windows 10 2004.
pub(crate) const DWMWA_USE_IMMERSIVE_DARK_MODE_OLD: u32 = 19;
/// The material behind the window, from Windows 11 22H2 on.
pub(crate) const DWMWA_SYSTEMBACKDROP_TYPE: u32 = 38;
pub(crate) const DWMSBT_NONE: i32 = 1;
/// The colours of the desktop's picture, which costs little: Mica.
pub(crate) const DWMSBT_MAINWINDOW: i32 = 2;
/// What is behind the window, blurred: acrylic.
pub(crate) const DWMSBT_TRANSIENTWINDOW: i32 = 3;
pub(crate) const SPI_GETHIGHCONTRAST: u32 = 0x0042;
pub(crate) const HCF_HIGHCONTRASTON: u32 = 1;
/// `HKEY_CURRENT_USER`.
pub(crate) const HKEY_CURRENT_USER: isize = 0x8000_0001_u32 as i32 as isize;
pub(crate) const RRF_RT_REG_DWORD: u32 = 0x0010;
pub(crate) const TME_LEAVE: u32 = 0x02;
pub(crate) const TME_NONCLIENT: u32 = 0x10;
pub(crate) const EVENT_SYSTEM_FOREGROUND: u32 = 0x0003;
pub(crate) const EVENT_SYSTEM_MOVESIZEEND: u32 = 0x000b;
pub(crate) const EVENT_OBJECT_CLOAKED: u32 = 0x8017;
pub(crate) const EVENT_OBJECT_UNCLOAKED: u32 = 0x8018;
pub(crate) const WINEVENT_OUTOFCONTEXT: u32 = 0;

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
    pub(crate) safe fn SetForegroundWindow(window: Hwnd) -> i32;
    pub(crate) fn LoadIconW(instance: Handle, name: *const u16) -> Handle;
    pub(crate) safe fn IsZoomed(window: Hwnd) -> i32;
    pub(crate) safe fn IsWindowVisible(window: Hwnd) -> i32;
    pub(crate) safe fn SetWindowPos(window: Hwnd, after: Hwnd, x: i32, y: i32, w: i32, h: i32, flags: u32) -> i32;
    pub(crate) safe fn GetClientRect(window: Hwnd, rect: &mut RECT) -> i32;
    pub(crate) safe fn ClientToScreen(window: Hwnd, point: &mut POINT) -> i32;
    pub(crate) safe fn ScreenToClient(window: Hwnd, point: &mut POINT) -> i32;
    pub(crate) safe fn RedrawWindow(window: Hwnd, rect: Option<&RECT>, region: Handle, flags: u32) -> i32;
    pub(crate) safe fn GetUpdateRect(window: Hwnd, rect: Option<&mut RECT>, erase: i32) -> i32;
    pub(crate) safe fn GetForegroundWindow() -> Hwnd;
    pub(crate) safe fn GetWindow(window: Hwnd, which: u32) -> Hwnd;
    pub(crate) safe fn GetAncestor(window: Hwnd, which: u32) -> Hwnd;
    pub(crate) safe fn WindowFromPoint(point: POINT) -> Hwnd;
    pub(crate) safe fn GetWindowRgnBox(window: Hwnd, rect: &mut RECT) -> i32;

    pub(crate) safe fn SetProcessDpiAwarenessContext(context: isize) -> i32;
    pub(crate) safe fn GetDpiForWindow(window: Hwnd) -> u32;
    pub(crate) safe fn AdjustWindowRectExForDpi(rect: &mut RECT, style: u32, menu: i32, ex: u32, dpi: u32) -> i32;
    pub(crate) safe fn MonitorFromWindow(window: Hwnd, otherwise: u32) -> Handle;
    pub(crate) safe fn MonitorFromRect(rect: &RECT, otherwise: u32) -> Handle;
    /// The size in `info` says whether it is a [`MONITORINFO`] or a [`MONITORINFOEXW`].
    pub(crate) fn GetMonitorInfoW(monitor: Handle, info: *mut MONITORINFO) -> i32;
    pub(crate) fn EnumDisplaySettingsW(display: *const u16, which: u32, mode: *mut DEVMODEW) -> i32;

    pub(crate) safe fn PeekMessageW(message: &mut MSG, window: Hwnd, first: u32, last: u32, remove: u32) -> i32;
    pub(crate) safe fn TranslateMessage(message: &MSG) -> i32;
    pub(crate) fn DispatchMessageW(message: *const MSG) -> isize;
    pub(crate) fn PostMessageW(window: Hwnd, message: u32, w: usize, l: isize) -> i32;
    pub(crate) fn SendMessageW(window: Hwnd, message: u32, w: usize, l: isize) -> isize;
    pub(crate) fn MsgWaitForMultipleObjectsEx(
        count: u32,
        handles: *const Handle,
        milliseconds: u32,
        wake: u32,
        flags: u32,
    ) -> u32;
    pub(crate) safe fn GetQueueStatus(flags: u32) -> u32;
    pub(crate) fn SetTimer(window: Hwnd, timer: usize, milliseconds: u32, procedure: *const c_void) -> usize;
    pub(crate) safe fn KillTimer(window: Hwnd, timer: usize) -> i32;
    pub(crate) fn SetWinEventHook(
        first: u32,
        last: u32,
        module: Handle,
        procedure: EventProcedure,
        process: u32,
        thread: u32,
        flags: u32,
    ) -> Handle;
    pub(crate) safe fn UnhookWinEvent(hook: Handle) -> i32;

    pub(crate) safe fn GetKeyState(key: i32) -> i16;
    pub(crate) safe fn GetKeyboardState(keys: &mut [u8; 256]) -> i32;
    pub(crate) safe fn GetKeyboardLayout(thread: u32) -> Handle;
    pub(crate) safe fn MapVirtualKeyExW(code: u32, how: u32, layout: Handle) -> u32;
    pub(crate) fn ToUnicodeEx(
        key: u32,
        scan: u32,
        keys: *const u8,
        text: *mut u16,
        length: i32,
        flags: u32,
        layout: Handle,
    ) -> i32;

    pub(crate) safe fn SetCapture(window: Hwnd) -> Hwnd;
    pub(crate) safe fn ReleaseCapture() -> i32;
    pub(crate) safe fn GetCursorPos(point: &mut POINT) -> i32;
    pub(crate) safe fn TrackMouseEvent(track: &mut TRACKMOUSEEVENT) -> i32;
    pub(crate) fn LoadCursorW(instance: Handle, name: *const u16) -> Handle;
    pub(crate) safe fn SetCursor(cursor: Handle) -> Handle;
    pub(crate) fn CreateIcon(
        instance: Handle,
        width: i32,
        height: i32,
        planes: u8,
        depth: u8,
        mask: *const u8,
        colours: *const u8,
    ) -> Handle;
    pub(crate) safe fn DestroyIcon(icon: Handle) -> i32;

    pub(crate) safe fn OpenClipboard(window: Hwnd) -> i32;
    pub(crate) safe fn CloseClipboard() -> i32;
    pub(crate) safe fn EmptyClipboard() -> i32;
    pub(crate) safe fn GetClipboardData(format: u32) -> Handle;
    pub(crate) fn SetClipboardData(format: u32, memory: Handle) -> Handle;
    pub(crate) fn RegisterClipboardFormatW(name: *const u16) -> u32;
    pub(crate) safe fn GetClipboardSequenceNumber() -> u32;

    pub(crate) fn SystemParametersInfoW(what: u32, number: u32, out: *mut c_void, how: u32) -> i32;
}

#[allow(non_snake_case)]
#[link(name = "kernel32", kind = "raw-dylib")]
unsafe extern "system" {
    pub(crate) fn GetModuleHandleW(name: *const u16) -> Handle;
    pub(crate) safe fn GlobalAlloc(flags: u32, bytes: usize) -> Handle;
    pub(crate) fn GlobalFree(memory: Handle) -> Handle;
    pub(crate) fn GlobalLock(memory: Handle) -> *mut c_void;
    pub(crate) fn GlobalUnlock(memory: Handle) -> i32;
    pub(crate) fn GlobalSize(memory: Handle) -> usize;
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
    pub(crate) fn DwmSetWindowAttribute(window: Hwnd, attribute: u32, value: *const c_void, size: u32) -> HResult;
    pub(crate) fn DwmGetWindowAttribute(window: Hwnd, attribute: u32, value: *mut c_void, size: u32) -> HResult;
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
    #[cfg_attr(test, allow(dead_code, reason = "the tests show the user nothing"))]
    pub(crate) fn Shell_NotifyIconW(message: u32, data: *const NOTIFYICONDATAW) -> i32;
    pub(crate) fn ExtractIconExW(
        file: *const u16,
        index: i32,
        large: *mut Handle,
        small: *mut Handle,
        count: u32,
    ) -> u32;
    pub(crate) fn SHDoDragDrop(
        window: Hwnd,
        data: *const IDataObject,
        source: *const c_void,
        allowed: u32,
        done: *mut u32,
    ) -> HResult;
    pub(crate) fn DragQueryFileW(drop: Handle, index: u32, path: *mut u16, length: u32) -> u32;
}

#[allow(non_snake_case)]
#[link(name = "ole32", kind = "raw-dylib")]
unsafe extern "system" {
    pub(crate) fn OleInitialize(reserved: *mut c_void) -> HResult;
    pub(crate) fn RegisterDragDrop(window: Hwnd, target: *const IDropTarget) -> HResult;
    pub(crate) safe fn RevokeDragDrop(window: Hwnd) -> HResult;
    pub(crate) fn ReleaseStgMedium(medium: *mut STGMEDIUM);
}

#[allow(non_snake_case)]
#[link(name = "imm32", kind = "raw-dylib")]
unsafe extern "system" {
    pub(crate) safe fn ImmAssociateContextEx(window: Hwnd, context: Handle, flags: u32) -> i32;
    pub(crate) safe fn ImmGetContext(window: Hwnd) -> Handle;
    pub(crate) safe fn ImmReleaseContext(window: Hwnd, context: Handle) -> i32;
    pub(crate) fn ImmGetCompositionStringW(context: Handle, which: u32, out: *mut c_void, bytes: u32) -> i32;
    pub(crate) safe fn ImmSetCandidateWindow(context: Handle, form: &CANDIDATEFORM) -> i32;
    pub(crate) safe fn ImmSetCompositionWindow(context: Handle, form: &COMPOSITIONFORM) -> i32;
    pub(crate) safe fn ImmNotifyIME(context: Handle, action: u32, index: u32, value: u32) -> i32;
}

#[allow(non_snake_case)]
#[link(name = "advapi32", kind = "raw-dylib")]
unsafe extern "system" {
    pub(crate) fn RegGetValueW(
        key: isize,
        path: *const u16,
        name: *const u16,
        flags: u32,
        kind: *mut u32,
        value: *mut c_void,
        size: *mut u32,
    ) -> i32;
}

/// The low and the high half of a message's argument.
pub(crate) fn halves(argument: usize) -> (u16, u16) {
    (argument as u16, (argument >> 16) as u16)
}

/// A point in a message's argument: each half is a signed number, as a screen
/// may be to the left of the main one.
pub(crate) fn point_in(argument: isize) -> POINT {
    let (x, y) = halves(argument as usize);
    POINT { x: i32::from(x as i16), y: i32::from(y as i16) }
}

/// The argument of a message that holds `point`.
pub(crate) fn argument_of(point: POINT) -> isize {
    (usize::from(point.x as u16) | usize::from(point.y as u16) << 16) as isize
}
