//! The window procedure: what the system says becomes [`Event`]s for the page.
//!
//! It answers what the system wants to know at once, such as the size of the
//! page or the shape of the pointer, from the window's own cells. It runs no
//! code of the page or the app, because the system may call it in the middle of
//! another call: a window that is maximized by a click is told its new size
//! before that click is over.

use std::ptr;

use organza::Point;
use organza_shell::Wheel;

use crate::border;
use crate::pointer;
use crate::sys::Hwnd;
use crate::sys::win32::*;
use crate::window::Window;

/// Something queued a closure for the page.
pub(crate) const WM_WAKE: u32 = WM_APP;

/// What the page is told, in the order it happened.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Event {
    /// The size, the scale or the state of the window changed. The window is asked for them.
    Resized,
    /// The window must be drawn again.
    Redraw,
    /// The pointer moved to this place, in points.
    Moved(Point),
    /// The pointer left the window.
    Left,
    /// The main button was pressed or released.
    Button(bool),
    /// The main button was released over another window, which did not say so.
    ButtonLost,
    /// The wheel moved.
    Wheel(Wheel),
    /// The window closes.
    Close,
}

/// The procedure of every window of Organza. Its window is in the message that creates it.
pub(crate) unsafe extern "system" fn procedure(handle: Hwnd, message: u32, w: usize, l: isize) -> isize {
    // SAFETY: `Opened::new` gives a window that lives until its handle is
    // destroyed, and the last message takes the pointer away. The system vouches
    // for the arguments of its messages, and nobody else sends them.
    unsafe {
        if message == WM_NCCREATE {
            let window = (*(l as *const CREATESTRUCTW)).params.cast::<Window>();
            (*window).created(handle);
            SetWindowLongPtrW(handle, GWLP_USERDATA, window as isize);
        }
        let Some(window) = (GetWindowLongPtrW(handle, GWLP_USERDATA) as *const Window).as_ref() else {
            return DefWindowProcW(handle, message, w, l);
        };
        let answer = window.message(message, w, l).unwrap_or_else(|| DefWindowProcW(handle, message, w, l));
        if message == WM_NCDESTROY {
            SetWindowLongPtrW(handle, GWLP_USERDATA, 0);
        }
        answer
    }
}

impl Window {
    /// Handles a message. `None` leaves it to the system.
    ///
    /// # Safety
    ///
    /// The arguments are those of the message, as the system or this crate made it.
    unsafe fn message(&self, message: u32, w: usize, l: isize) -> Option<isize> {
        let window = self.handle();
        // SAFETY: the caller vouches for the arguments, which go on as they came.
        let default = |w: usize, l: isize| unsafe { DefWindowProcW(window, message, w, l) };
        match message {
            WM_NCCALCSIZE if !self.border.decorations => {
                // SAFETY: both forms of this message begin with the place of the
                // window, and its page is written over it.
                let rect = unsafe { &mut *(l as *mut RECT) };
                *rect = border::page_of(*rect, IsZoomed(window) != 0);
            }
            // The system would draw its title bar over the page of a window without one.
            WM_NCACTIVATE if !self.border.decorations => return Some(default(w, -1)),
            WM_GETMINMAXINFO => {
                // SAFETY: the message has the limits, for the window to change.
                self.border.limit(unsafe { &mut *(l as *mut MINMAXINFO) }, GetDpiForWindow(window));
            }
            WM_GETDPISCALEDSIZE => {
                if IsZoomed(window) != 0 || IsIconic(window) != 0 {
                    return None;
                }
                let mut page = RECT::default();
                GetClientRect(window, &mut page);
                let (x, y) = self.border.rescaled(page, GetDpiForWindow(window), w as u32);
                // SAFETY: the message has a place for the size, which is two numbers.
                unsafe { *(l as *mut POINT) = POINT { x, y } };
                return Some(1);
            }
            WM_DPICHANGED => {
                // SAFETY: the message has the place that the window goes to.
                let place = unsafe { *(l as *const RECT) };
                let (width, height) = (place.width(), place.height());
                let flags = SWP_NOZORDER | SWP_NOACTIVATE;
                SetWindowPos(window, ptr::null_mut(), place.left, place.top, width, height, flags);
                // A maximized window may have the same size on both screens.
                self.tell(Event::Resized);
                self.step_now();
            }
            WM_SIZE => {
                self.tell(Event::Resized);
                self.step_now();
            }
            WM_PAINT => {
                // A paint that was asked for, and not needed, has nothing to update.
                if GetUpdateRect(window, None, 0) != 0 {
                    self.tell(Event::Redraw);
                }
                default(w, l);
            }
            // The page is drawn over all of the window.
            WM_ERASEBKGND => return Some(1),
            WM_CLOSE | WM_DESTROY => self.tell(Event::Close),
            WM_ENDSESSION if w != 0 => {
                // The program may be ended as soon as this is answered.
                self.tell(Event::Close);
                self.step();
            }
            WM_MOUSEMOVE => {
                if w & MK_LBUTTON == 0 && self.pressed.take() {
                    ReleaseCapture();
                    self.pointer.set(None);
                    self.tell(Event::ButtonLost);
                }
                self.pointer_at(point_in(l));
            }
            WM_MOUSELEAVE => {
                self.inside.set(false);
                self.pointer.set(None);
                self.tell(Event::Left);
            }
            WM_LBUTTONDOWN => {
                self.pointer_at(point_in(l));
                SetCapture(window);
                self.pressed.set(true);
                self.tell(Event::Button(true));
            }
            WM_LBUTTONUP => {
                self.pointer_at(point_in(l));
                self.pressed.set(false);
                ReleaseCapture();
                self.tell(Event::Button(false));
            }
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
                self.tell(Event::Wheel(pointer::wheel(message, w)));
            }
            WM_SETCURSOR if halves(l as usize).0 == HTCLIENT => {
                SetCursor(pointer::load(self.shape.get()));
                return Some(1);
            }
            _ => return None,
        }
        Some(0)
    }

    /// Tells the page something. It hears it at the next step.
    pub(crate) fn tell(&self, event: Event) {
        let mut events = self.events.borrow_mut();
        if event != Event::Resized || events.back() != Some(&Event::Resized) {
            events.push_back(event);
        }
    }

    /// The pointer is at `at` in the page, in device pixels.
    fn pointer_at(&self, at: POINT) {
        let window = self.handle();
        let mut page = RECT::default();
        GetClientRect(window, &mut page);
        let inside = (0..page.right).contains(&at.x) && (0..page.bottom).contains(&at.y);
        match (self.inside.replace(inside), inside) {
            (false, true) => {
                let size = size_of::<TRACKMOUSEEVENT>() as u32;
                TrackMouseEvent(&mut TRACKMOUSEEVENT { size, flags: TME_LEAVE, window, hover: 0 });
            }
            // It left while the button is down, so the window still has it.
            (true, false) => self.tell(Event::Left),
            _ => {}
        }
        // The system repeats the last place when a window near it changes.
        if self.pointer.replace(Some(at)) != Some(at) {
            self.tell(Event::Moved(border::point_in_points(at, border::scale(GetDpiForWindow(window)))));
        }
    }
}
