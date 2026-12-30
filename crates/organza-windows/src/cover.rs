//! Whether anybody can see the window.
//!
//! Windows says when a window is minimized, and not when others cover all of it.
//! [`covered`] looks at the windows above it, and [`Watch`] tells the window when
//! something happened that may have changed the answer: the user went to another
//! window, or let go of one that was moved or resized. Nothing is asked while
//! nothing happens.
//!
//! A window that is taken for covered and is not would stand still in front of
//! the user, so a window above counts only when it surely hides what is behind it.

use std::cell::Cell;
use std::ffi::c_void;
use std::ptr;

use crate::sys::win32::*;
use crate::sys::{Handle, Hwnd};

/// The most windows that are looked at. The list can change while it is read.
const MOST: usize = 1000;

/// Whether no part of the page of `window` can be seen: it is hidden, on another
/// virtual desktop, or behind other windows.
pub(crate) fn covered(window: Hwnd) -> bool {
    if IsWindowVisible(window) == 0 || is_cloaked(window) {
        return true;
    }
    let above = std::iter::successors(Some(window), |of| Some(GetWindow(*of, GW_HWNDPREV)));
    let above = above.skip(1).take(MOST).take_while(|of| !of.is_null());
    is_behind(page_on_screen(window), above.filter_map(opaque_part))
}

/// The page of `window` on the screen.
fn page_on_screen(window: Hwnd) -> RECT {
    let (mut page, mut corner) = (RECT::default(), POINT::default());
    GetClientRect(window, &mut page);
    ClientToScreen(window, &mut corner);
    RECT { left: corner.x, top: corner.y, right: corner.x + page.right, bottom: corner.y + page.bottom }
}

/// The part of the screen that a window surely hides, if there is one.
fn opaque_part(window: Hwnd) -> Option<RECT> {
    if IsWindowVisible(window) == 0 || IsIconic(window) != 0 || is_cloaked(window) {
        return None;
    }
    // Windows of these styles can be seen through, or are larger than what they show.
    let see_through = WS_EX_TRANSPARENT | WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOREDIRECTIONBITMAP;
    let unshaped = GetWindowRgnBox(window, &mut RECT::default()) == 0;
    if GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 & see_through != 0 || !unshaped {
        return None;
    }
    // Its place has the borders that the pointer finds and nobody sees. This is without them.
    attribute(window, DWMWA_EXTENDED_FRAME_BOUNDS)
}

/// Whether the system hides a window that says it is shown, as on another virtual desktop.
fn is_cloaked(window: Hwnd) -> bool {
    attribute::<u32>(window, DWMWA_CLOAKED).is_some_and(|reasons| reasons != 0)
}

/// An attribute that the compositor has for a window: a number or a rectangle.
fn attribute<T: Copy + Default>(window: Hwnd, which: u32) -> Option<T> {
    let mut value = T::default();
    // SAFETY: the value has the size that is told, and both types it is asked for are plain numbers.
    let got = unsafe {
        DwmGetWindowAttribute(window, which, ptr::from_mut(&mut value).cast::<c_void>(), size_of::<T>() as u32)
    };
    (got.0 >= 0).then_some(value)
}

/// Whether the rectangles `above` hide all of `page` together. A page without pixels is not hidden.
fn is_behind(page: RECT, above: impl IntoIterator<Item = RECT>) -> bool {
    let has_pixels = |rect: &RECT| rect.width() > 0 && rect.height() > 0;
    if !has_pixels(&page) {
        return false;
    }
    let mut seen = vec![page];
    for hides in above {
        seen = seen.into_iter().flat_map(|part| around(part, hides)).filter(has_pixels).collect();
        if seen.is_empty() {
            return true;
        }
    }
    false
}

/// What is left of `part` above, below, to the left and to the right of `hole`. Some are empty.
fn around(part: RECT, hole: RECT) -> [RECT; 4] {
    let (top, bottom) = (hole.top.clamp(part.top, part.bottom), hole.bottom.clamp(part.top, part.bottom));
    [
        RECT { bottom: top, ..part },
        RECT { top: bottom, ..part },
        RECT { top, bottom, right: hole.left.min(part.right), ..part },
        RECT { top, bottom, left: hole.right.max(part.left), ..part },
    ]
}

thread_local! {
    /// The window of this thread, and the message it wants when it may be covered or seen again.
    static WATCHED: Cell<Option<(Hwnd, u32)>> = const { Cell::new(None) };
}

/// Has every [`Watch`] of this thread post `message` to `window` from now on.
pub(crate) fn tell(window: Hwnd, message: u32) {
    WATCHED.set(Some((window, message)));
}

/// Tells a window of this thread, which [`tell`] names, that windows changed their places.
pub(crate) struct Watch(Vec<Handle>);

impl Watch {
    pub(crate) fn new() -> Watch {
        let events = [
            (EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
            (EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZEEND),
            (EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
        ];
        // SAFETY: the procedure is there for as long as the program, and out of
        // context means that no library is put into other programs.
        let hook = |(first, last)| unsafe {
            SetWinEventHook(first, last, ptr::null_mut(), happened, 0, 0, WINEVENT_OUTOFCONTEXT)
        };
        Watch(events.map(hook).into_iter().filter(|hook| !hook.is_null()).collect())
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        for hook in &self.0 {
            UnhookWinEvent(*hook);
        }
    }
}

/// Called on the window's own thread, while it looks for messages.
unsafe extern "system" fn happened(_: Handle, _: u32, _: Hwnd, object: i32, _: i32, _: u32, _: u32) {
    // Zero is the window itself, and not a part of it.
    if object == 0
        && let Some((window, message)) = WATCHED.get()
    {
        // SAFETY: the message is the window's own, and has no arguments.
        unsafe { PostMessageW(window, message, 0, 0) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAGE: RECT = RECT { left: 100, top: 100, right: 300, bottom: 200 };

    #[test]
    fn a_window_in_front_of_the_whole_page_hides_it() {
        assert!(is_behind(PAGE, [PAGE]));
        assert!(is_behind(PAGE, [RECT { left: 0, top: 0, right: 1920, bottom: 1080 }]));
        assert!(!is_behind(PAGE, []));
    }

    #[test]
    fn a_part_that_shows_is_enough_to_be_seen() {
        for hides in [
            RECT { left: 101, ..PAGE },
            RECT { top: 101, ..PAGE },
            RECT { right: 299, ..PAGE },
            RECT { bottom: 199, ..PAGE },
            RECT { left: 150, top: 150, right: 160, bottom: 160 },
            RECT { left: 300, top: 100, right: 500, bottom: 200 },
            RECT { left: 0, top: 0, right: 99, bottom: 99 },
        ] {
            assert!(!is_behind(PAGE, [hides]), "{hides:?}");
        }
    }

    #[test]
    fn several_windows_hide_the_page_together() {
        let (left, right) = (RECT { right: 180, ..PAGE }, RECT { left: 170, ..PAGE });
        assert!(is_behind(PAGE, [left, right]));
        let quarters = [
            RECT { right: 200, bottom: 150, ..PAGE },
            RECT { left: 200, bottom: 150, ..PAGE },
            RECT { right: 200, top: 150, ..PAGE },
            RECT { left: 200, top: 150, ..PAGE },
        ];
        assert!(is_behind(PAGE, quarters));
        assert!(!is_behind(PAGE, quarters[..3].iter().copied()));
    }

    #[test]
    fn a_page_without_pixels_is_not_behind_anything() {
        assert!(!is_behind(RECT { right: 100, ..PAGE }, [PAGE]));
    }
}
