//! The sizes of a window: its page inside the system's border, on a screen with
//! its own scale, and a maximized window without a border.
//!
//! A window without decorations keeps the system's styles, so it is animated,
//! snapped and minimized as any other. Only its page is as large as the whole
//! window ([`page_of`]), and the system still draws its shadow because one pixel
//! of the border is said to reach into the page ([`reach_in`]).

use std::ptr;

use organza::{Point, Size, WindowOptions};

use crate::sys::win32::*;
use crate::sys::{Handle, Hwnd};

/// The styles of every window.
pub(crate) const STYLE: u32 = WS_OVERLAPPEDWINDOW;

/// The rest of the styles: it is in the taskbar, and the system keeps no
/// picture of its page, as the renderer does.
pub(crate) const EX_STYLE: u32 = WS_EX_APPWINDOW | WS_EX_NOREDIRECTIONBITMAP;

/// The points a window that fits leaves free on its screen, for the taskbar and the title bar.
const SPARE: f64 = 40.;

/// The pixels of a screen edge that a taskbar which hides needs, to notice the pointer.
const TRAY_EDGE: i32 = 2;

/// The scale of a window or a screen with this many dots per inch.
pub(crate) fn scale(dpi: u32) -> f64 {
    f64::from(dpi) / 96.
}

/// A length in device pixels, from points.
fn pixels(points: f64, scale: f64) -> i32 {
    (points * scale).round() as i32
}

/// A size in points, from device pixels.
pub(crate) fn size_in_points(width: i32, height: i32, scale: f64) -> Size {
    Size { w: (f64::from(width) / scale) as f32, h: (f64::from(height) / scale) as f32 }
}

/// A point in points, from device pixels.
pub(crate) fn point_in_points(at: POINT, scale: f64) -> Point {
    Point { x: (f64::from(at.x) / scale) as f32, y: (f64::from(at.y) / scale) as f32 }
}

/// Whether the window that `options` asks for fits on a screen of this size in points.
pub(crate) fn has_room(options: &WindowOptions, width: f64, height: f64) -> bool {
    options.width + SPARE <= width && options.height + SPARE <= height
}

/// The dots per inch of the main screen, and its size in device pixels.
pub(crate) fn main_screen() -> (u32, i32, i32) {
    let monitor = MonitorFromWindow(ptr::null_mut(), MONITOR_DEFAULTTOPRIMARY);
    let (mut dpi, mut same) = (96, 96);
    // A failure leaves the numbers as they are.
    let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
    let screen = monitor_info(monitor).monitor;
    (dpi, screen.width(), screen.height())
}

fn monitor_info(monitor: Handle) -> MONITORINFO {
    let mut info = MONITORINFO { size: size_of::<MONITORINFO>() as u32, ..Default::default() };
    // SAFETY: the size is that of the structure. A monitor that is gone leaves it as it is.
    unsafe { GetMonitorInfoW(monitor, &mut info) };
    info
}

/// What the border of a window is made for.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Border {
    /// Whether the system draws its title bar and borders.
    pub(crate) decorations: bool,
    /// The least size of the page, in points.
    pub(crate) min_size: Option<(f64, f64)>,
}

impl Border {
    /// The size of a window whose page has `width` by `height` device pixels.
    pub(crate) fn around(&self, width: i32, height: i32, dpi: u32) -> (i32, i32) {
        let mut rect = RECT { left: 0, top: 0, right: width, bottom: height };
        if self.decorations {
            AdjustWindowRectExForDpi(&mut rect, STYLE, 0, EX_STYLE, dpi);
        }
        (rect.width(), rect.height())
    }

    /// The size of a window whose page has `width` by `height` points, and no less than its least size.
    pub(crate) fn outer(&self, width: f64, height: f64, dpi: u32) -> (i32, i32) {
        let (least_width, least_height) = self.min_size.unwrap_or_default();
        let scale = scale(dpi);
        self.around(pixels(width.max(least_width), scale), pixels(height.max(least_height), scale), dpi)
    }

    /// `WM_GETMINMAXINFO`: the user gives the window no less than its least size.
    pub(crate) fn limit(&self, limits: &mut MINMAXINFO, dpi: u32) {
        if let Some((width, height)) = self.min_size {
            let (x, y) = self.outer(width, height, dpi);
            limits.min_track = POINT { x, y };
        }
    }

    /// `WM_GETDPISCALEDSIZE`: the size that keeps the page as large in points
    /// when the window goes from a screen of `from` to one of `to` dots per inch.
    pub(crate) fn rescaled(&self, page: RECT, from: u32, to: u32) -> (i32, i32) {
        let ratio = f64::from(to) / f64::from(from);
        self.around(pixels(f64::from(page.width()), ratio), pixels(f64::from(page.height()), ratio), to)
    }
}

/// `WM_NCCALCSIZE` of a window without decorations: its page, from the place of
/// the window. A maximized window is larger than its screen by the borders that
/// it does not have, so its page is the part of the screen that is free.
pub(crate) fn page_of(window: RECT, maximized: bool) -> RECT {
    if !maximized {
        return window;
    }
    let info = monitor_info(MonitorFromRect(&window, MONITOR_DEFAULTTONEAREST));
    let hidden = [0, 1, 2, 3].map(|edge| hides_a_taskbar(edge, info.monitor));
    free_of_taskbars(info, hidden)
}

/// The part of a screen that no taskbar needs: neither one that shows, nor one
/// that hides behind the left, top, right or bottom edge.
fn free_of_taskbars(screen: MONITORINFO, hidden: [bool; 4]) -> RECT {
    let [left, top, right, bottom] = hidden.map(|hides| if hides { TRAY_EDGE } else { 0 });
    let RECT { left: l, top: t, right: r, bottom: b } = screen.monitor;
    let work = screen.work;
    RECT {
        left: work.left.max(l + left),
        top: work.top.max(t + top),
        right: work.right.min(r - right),
        bottom: work.bottom.min(b - bottom),
    }
}

/// Whether a taskbar that hides itself is behind this edge of the screen.
fn hides_a_taskbar(edge: u32, screen: RECT) -> bool {
    let size = size_of::<APPBARDATA>() as u32;
    let mut data = APPBARDATA { size, window: ptr::null_mut(), message: 0, edge, rect: screen, argument: 0 };
    SHAppBarMessage(ABM_GETAUTOHIDEBAREX, &mut data) != 0
}

/// Lets the border of the system reach into the page. A window without `decorations` has one pixel of it, which gives
/// it the shadow and the round corners of one that has them. In one with them it is all of the page while there is
/// `glass`, so that the material is behind it. The system would draw its buttons on such a page without decorations.
pub(crate) fn reach_in(window: Hwnd, glass: bool, decorations: bool) {
    let all = match (decorations, glass) {
        (true, true) => -1,
        (true, false) => 0,
        (false, _) => 1,
    };
    // Without the compositor there are no shadows, and nothing to report.
    let _ = DwmExtendFrameIntoClientArea(window, &MARGINS { left: all, right: all, top: all, bottom: all });
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAIN: Border = Border { decorations: true, min_size: None };
    const BARE: Border = Border { decorations: false, min_size: Some((320., 200.)) };

    #[test]
    fn a_screen_has_room_for_a_window_with_points_to_spare() {
        let options = WindowOptions { width: 1400., height: 900., ..Default::default() };
        let room = |width: f64, height: f64, scale: f64| has_room(&options, width / scale, height / scale);
        assert!(room(1920., 1080., 1.) && room(2560., 1440., 1.25) && room(1440., 940., 1.));
        assert!(!room(1439., 940., 1.) && !room(1440., 939., 1.));
        assert!(!room(1366., 768., 1.) && !room(1024., 768., 1.) && !room(1920., 1080., 1.5));
    }

    #[test]
    fn a_device_pixel_point_becomes_a_logical_one() {
        assert_eq!(point_in_points(POINT { x: 300, y: 150 }, 1.5), Point { x: 200., y: 100. });
        assert_eq!(point_in_points(POINT { x: -3, y: 0 }, 1.5), Point { x: -2., y: 0. });
    }

    #[test]
    fn the_page_has_the_window_size_in_points() {
        assert_eq!(size_in_points(3000, 1500, 2.), Size { w: 1500., h: 750. });
        assert_eq!(size_in_points(300, 150, 1.5), Size { w: 200., h: 100. });
    }

    #[test]
    fn a_window_without_decorations_is_as_large_as_its_page() {
        assert_eq!(BARE.outer(560., 320., 96), (560, 320));
        assert_eq!(BARE.outer(560., 320., 144), (840, 480));
        assert_eq!(BARE.outer(10., 10., 144), (480, 300), "and no less than its least size");
    }

    #[test]
    fn decorations_go_around_the_page_and_grow_with_the_screen() {
        let ((width, height), (large, _)) = (PLAIN.outer(560., 320., 96), PLAIN.outer(560., 320., 192));
        assert!(width > 560 && height > 340, "{width} by {height}");
        assert!(large > 1120);
    }

    #[test]
    fn the_least_size_is_the_one_of_the_page() {
        let mut limits = MINMAXINFO {
            reserved: POINT::default(),
            max_size: POINT::default(),
            max_position: POINT::default(),
            min_track: POINT { x: 7, y: 7 },
            max_track: POINT::default(),
        };
        PLAIN.limit(&mut limits, 96);
        assert_eq!(limits.min_track, POINT { x: 7, y: 7 }, "the system's own");
        BARE.limit(&mut limits, 120);
        assert_eq!(limits.min_track, POINT { x: 400, y: 250 });
    }

    #[test]
    fn a_window_that_goes_to_another_screen_keeps_its_size_in_points() {
        let page = RECT { left: 0, top: 0, right: 600, bottom: 301 };
        assert_eq!(BARE.rescaled(page, 96, 144), (900, 452));
        assert_eq!(BARE.rescaled(RECT { right: 900, bottom: 452, ..page }, 144, 96), (600, 301));
        let (width, _) = PLAIN.rescaled(page, 96, 144);
        assert_eq!(width, PLAIN.outer(600., 301., 144).0);
    }

    #[test]
    fn a_maximized_page_leaves_every_taskbar_its_place() {
        let screen = |work| MONITORINFO {
            monitor: RECT { left: -1920, top: 0, right: 0, bottom: 1080 },
            work,
            ..Default::default()
        };
        let shown = RECT { left: -1920, top: 0, right: 0, bottom: 1032 };
        assert_eq!(free_of_taskbars(screen(shown), [false; 4]), shown);
        let hidden = screen(screen(shown).monitor);
        let bottom = free_of_taskbars(hidden, [false, false, false, true]);
        assert_eq!(bottom, RECT { left: -1920, top: 0, right: 0, bottom: 1078 });
        let sides = free_of_taskbars(hidden, [true, true, true, false]);
        assert_eq!(sides, RECT { left: -1918, top: 2, right: -2, bottom: 1080 });
    }

    #[test]
    fn a_page_without_a_border_is_the_window_and_stays_on_the_screen_when_it_is_maximized() {
        let place = RECT { left: 10, top: 20, right: 300, bottom: 200 };
        assert_eq!(page_of(place, false), place);
        let (_, width, height) = main_screen();
        let page = page_of(RECT { left: -8, top: -8, right: width + 8, bottom: height + 8 }, true);
        assert!(page.left >= 0 && page.top >= 0 && page.right <= width && page.bottom <= height, "{page:?}");
        assert!(page.width() > width / 2 && page.height() > height / 2, "{page:?}");
    }
}
