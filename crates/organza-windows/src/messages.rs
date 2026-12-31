//! The window procedure: what the system says becomes [`Event`]s for the page.
//!
//! It answers what the system wants to know at once, such as the size of the
//! page or the shape of the pointer, from the window's own cells. It runs no
//! code of the page or the app, because the system may call it in the middle of
//! another call: a window that is maximized by a click is told its new size
//! before that click is over.
//!
//! While the user moves or resizes the window, or a menu is open, the system runs
//! a loop of its own inside one message, and ours stands still. The messages of
//! that loop come *nested*. Each event then asks for a paint, which the system
//! gives when no input waits, and the paint does a step of our loop. The loop of
//! a menu loses such paints. It says when it has given out its messages, so each
//! event posts one there, and our loop runs while the menu has nothing to do.

use std::ptr;

use organza::{Point, PointerButton};
use organza_shell::{KeyPress, Modifiers, Wheel};

use crate::access;
use crate::border;
use crate::ime;
use crate::pointer;
use crate::program::{self, DEPTH, MENU};
use crate::sys::Hwnd;
use crate::sys::win32::*;
use crate::theme;
use crate::window::Window;

/// Something queued a closure for the page.
pub(crate) const WM_WAKE: u32 = WM_APP;

/// Windows changed their places, so this one may be covered or seen again.
pub(crate) const WM_LOOK: u32 = WM_APP + 1;

/// The icon of a notification says what the user did with it: its number, and then what.
pub(crate) const WM_NOTICE: u32 = WM_APP + 2;

/// The page left a press of the secondary button on its title bar to the system, at this point of the screen.
pub(crate) const WM_TITLE_MENU: u32 = WM_APP + 4;
/// The page wants files dragged out of the window.
pub(crate) const WM_DRAG: u32 = WM_APP + 3;

/// The timer that asks for a step inside the system's loop.
const STEP_TIMER: usize = 1;

/// The part of the window that the system takes the pointer to be over.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Part {
    /// The page.
    #[default]
    Page,
    /// The frame, which a button of the page is said to belong to.
    Frame,
}

/// What the page is told, in the order it happened.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Event {
    /// The size, the scale or the state of the window changed. The window is asked for them.
    Resized,
    /// The window must be drawn again.
    Redraw,
    /// A display was set another way.
    Display,
    /// The device that draws the page is gone, and the last frame may be too.
    DeviceLost,
    /// The pointer moved to this place, in points.
    Moved(Point),
    /// The pointer left the window.
    Left,
    /// The main button was pressed or released.
    Button(bool),
    /// Another button than the main one was pressed.
    Other(PointerButton),
    /// The main button was released over another window, which did not say so.
    ButtonLost,
    /// The wheel moved.
    Wheel(Wheel),
    /// These modifier keys are held now.
    Held(Modifiers),
    /// A key was pressed.
    Key(KeyPress),
    /// The input method composed or committed text.
    Method(ime::Step),
    /// The window got the keyboard, or lost it.
    Focus(bool),
    /// The icon of a notification with this number says so.
    Notice(u32, u32),
    /// The files that were dragged out of the window were let go, wherever that was.
    DragEnded,
    /// The window closes.
    Close,
    /// The user or another program wants the window closed.
    AskToClose,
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
        DEPTH.set(DEPTH.get() + 1);
        let answer = window.message(message, w, l).unwrap_or_else(|| DefWindowProcW(handle, message, w, l));
        DEPTH.set(DEPTH.get() - 1);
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
            // Windows 11 shows its snap layouts over a button that is said to maximize the window.
            WM_NCHITTEST if !self.border.decorations && self.is_maximize_button_at(point_in(l)) => {
                return Some(HTMAXBUTTON as isize);
            }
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
            WM_WINDOWPOSCHANGED | WM_SHOWWINDOW => {
                self.may_be_seen();
                return None;
            }
            WM_PAINT => {
                // A paint that was asked for, and not needed, has nothing to update.
                if GetUpdateRect(window, None, 0) != 0 {
                    self.tell(Event::Redraw);
                }
                default(w, l);
                if self.is_nested() && MENU.get().is_null() {
                    self.go_on();
                }
            }
            // The page is drawn over all of the window.
            WM_ERASEBKGND => return Some(1),
            WM_CLOSE => self.tell(Event::AskToClose),
            WM_DESTROY => {
                access::closed(window);
                self.tell(Event::Close);
            }
            // A screen reader asks for the page.
            WM_GETOBJECT => return access::answer(window, w, l, &self.lent()),
            WM_DISPLAYCHANGE => {
                self.tell(Event::Display);
                return None;
            }
            WM_ENDSESSION if w != 0 => {
                // The program may be ended as soon as this is answered.
                self.tell(Event::Close);
                self.step();
            }
            WM_SETFOCUS => {
                self.may_be_seen();
                self.ask_modifiers();
                self.tell(Event::Focus(true));
            }
            WM_KILLFOCUS => {
                self.modifiers.set(Modifiers::default());
                self.tell(Event::Focus(false));
            }
            // Reading the key would take away the character that opens the menu of the window.
            WM_SYSKEYDOWN if w == usize::from(VK_SPACE) => {
                self.ask_modifiers();
                return None;
            }
            WM_KEYDOWN | WM_SYSKEYDOWN => {
                self.ask_modifiers();
                if let Some(press) = self.keyboard.read(window, message, w, l) {
                    self.tell(Event::Key(press));
                }
                // Alt with F4 is the system's. F10 alone would have it look for a menu.
                return (message == WM_KEYDOWN || w == usize::from(VK_F10)).then_some(0);
            }
            WM_KEYUP | WM_SYSKEYUP => self.ask_modifiers(),
            WM_CHAR => {
                if let Some(press) = self.keyboard.lone(w as u16) {
                    self.tell(Event::Key(press));
                }
            }
            // The system would look for a menu, and beep. With the space bar it opens the one of the window.
            WM_SYSCHAR if w != usize::from(VK_SPACE) => {}
            WM_DEADCHAR | WM_SYSDEADCHAR => {}
            WM_MENUCHAR => return Some(MNC_CLOSE << 16),
            WM_IME_SETCONTEXT => return Some(default(w, l & !ISC_SHOWUICOMPOSITIONWINDOW)),
            WM_IME_STARTCOMPOSITION => self.method.started(window),
            WM_IME_COMPOSITION => self.tell_all(self.method.changed(window, l as u32)),
            WM_IME_ENDCOMPOSITION => {
                self.tell_all(self.method.ended(window));
                return None;
            }
            WM_MOUSEMOVE => {
                if w & MK_LBUTTON == 0 && self.pressed.take() {
                    ReleaseCapture();
                    self.pointer.set(None);
                    self.tell(Event::ButtonLost);
                }
                self.pointer_at(point_in(l), Part::Page);
            }
            // The messages of a button that is said to belong to the frame have points of the screen.
            WM_NCMOUSEMOVE if w == usize::from(HTMAXBUTTON) => {
                self.pointer_at(self.on_page(point_in(l)), Part::Frame);
                return None;
            }
            // The one of the part that the pointer went to may come before the one of the part that it left.
            WM_MOUSELEAVE => self.pointer_left(Part::Page),
            WM_NCMOUSELEAVE => {
                self.pointer_left(Part::Frame);
                return None;
            }
            WM_LBUTTONDOWN => self.press_at(point_in(l), Part::Page),
            WM_NCLBUTTONDOWN | WM_NCLBUTTONDBLCLK if w == usize::from(HTMAXBUTTON) => {
                self.press_at(self.on_page(point_in(l)), Part::Frame);
            }
            WM_LBUTTONUP => {
                self.pointer_at(point_in(l), Part::Page);
                self.ask_modifiers();
                self.pressed.set(false);
                ReleaseCapture();
                self.tell(Event::Button(false));
            }
            WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN => {
                self.pointer_at(point_in(l), Part::Page);
                self.ask_modifiers();
                if let Some(button) = pointer::other_button(message, w) {
                    self.tell(Event::Other(button));
                }
                // The system wants to hear so of the buttons at the side.
                return Some(isize::from(message == WM_XBUTTONDOWN));
            }
            WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
                self.ask_modifiers();
                self.tell(Event::Wheel(pointer::wheel(message, w)));
            }
            WM_SETCURSOR if halves(l as usize).0 == HTCLIENT => {
                SetCursor(pointer::load(self.shape.get()));
                return Some(1);
            }
            WM_NCLBUTTONDOWN | WM_NCRBUTTONDOWN | WM_SYSCOMMAND => return Some(self.systems_loop(message, w, l)),
            WM_ENTERMENULOOP | WM_EXITMENULOOP => {
                MENU.set(if message == WM_ENTERMENULOOP { window } else { ptr::null_mut() });
                return None;
            }
            WM_ENTERIDLE if !MENU.get().is_null() => self.go_on_idle(),
            WM_SETTINGCHANGE => {
                if theme::follow(window, self.material.get().map(|material| material.dark)) {
                    self.tell(Event::Redraw);
                }
                return None;
            }
            WM_TIMER if w == STEP_TIMER => {
                KillTimer(window, STEP_TIMER);
                self.ask_step_when_nested();
            }
            WM_WAKE if MENU.get().is_null() => self.ask_step_when_nested(),
            WM_TITLE_MENU => return Some(self.systems_loop(WM_POPUPSYSTEMMENU, 0, l)),
            WM_DRAG => self.drag_files_out(),
            WM_NOTICE => self.tell(Event::Notice(w as u32, l as u32)),
            WM_LOOK => {
                program::stir();
                self.ask_step_when_nested();
            }
            _ => return None,
        }
        Some(0)
    }

    /// Gives the system a message that may start a loop of its own: the user moves
    /// or resizes the window, or opens its menu.
    fn systems_loop(&self, message: u32, w: usize, l: isize) -> isize {
        let window = self.handle();
        self.ask_step();
        if message == WM_NCLBUTTONDOWN && w == usize::from(HTCAPTION) {
            // The system waits half a second for the pointer to move, unless something else comes.
            // SAFETY: a move to a corner of the page, which has no pointer in its arguments.
            unsafe { PostMessageW(window, WM_MOUSEMOVE, MK_LBUTTON, 0) };
        }
        // SAFETY: the arguments are those that the message came with.
        let answer = unsafe { DefWindowProcW(window, message, w, l) };
        if message == WM_NCLBUTTONDOWN && self.handed.take() {
            // The system took the release of the button that the page had seen pressed.
            self.tell(Event::Button(false));
        }
        answer
    }

    /// Tells the page something. It hears it at the next step.
    pub(crate) fn tell(&self, event: Event) {
        let mut events = self.events.borrow_mut();
        if event != Event::Resized || events.back() != Some(&Event::Resized) {
            events.push_back(event);
        }
        drop(events);
        self.ask_step_when_nested();
    }

    fn tell_all(&self, steps: Vec<ime::Step>) {
        steps.into_iter().map(Event::Method).for_each(|event| self.tell(event));
    }

    /// Tells the page which modifier keys are held, when that changed.
    pub(crate) fn ask_modifiers(&self) {
        let held = self.keyboard.held();
        if self.modifiers.replace(held) != held {
            self.tell(Event::Held(held));
        }
    }

    /// A point of the screen on the page, in device pixels.
    fn on_page(&self, mut at: POINT) -> POINT {
        ScreenToClient(self.handle(), &mut at);
        at
    }

    /// The main button went down at `at` in the page, in device pixels.
    fn press_at(&self, at: POINT, part: Part) {
        self.pointer_at(at, part);
        self.ask_modifiers();
        SetCapture(self.handle());
        self.pressed.set(true);
        self.tell(Event::Button(true));
    }

    /// The pointer left a part of the window. It may be over the other one by now.
    fn pointer_left(&self, part: Part) {
        if self.part.get() == part {
            self.inside.set(false);
            self.pointer.set(None);
            self.tell(Event::Left);
        }
    }

    /// The pointer is at `at` in the page, in device pixels, which the system takes for this part.
    fn pointer_at(&self, at: POINT, part: Part) {
        self.may_be_seen();
        let window = self.handle();
        let mut page = RECT::default();
        GetClientRect(window, &mut page);
        let is_in_page = (0..page.right).contains(&at.x) && (0..page.bottom).contains(&at.y);
        let is_over_another = is_in_page && self.is_over_another(at);
        self.is_over_another.set(is_over_another);
        let inside = is_in_page && !is_over_another;
        let was_inside = self.inside.replace(inside);
        if inside && (self.part.replace(part) != part || !was_inside) {
            let size = size_of::<TRACKMOUSEEVENT>() as u32;
            let flags = if part == Part::Frame { TME_LEAVE | TME_NONCLIENT } else { TME_LEAVE };
            TrackMouseEvent(&mut TRACKMOUSEEVENT { size, flags, window, hover: 0 });
        }
        if was_inside && !inside {
            // It left while the button is down, so the window still has it.
            self.tell(Event::Left);
        }
        // The system repeats the last place when a window near it changes.
        if self.pointer.replace(Some(at)) != Some(at) && !is_over_another {
            self.ask_modifiers();
            self.tell(Event::Moved(border::point_in_points(at, border::scale(GetDpiForWindow(window)))));
        }
    }

    /// Whether another window covers this one at `at`, which matters to a drag that can go on there.
    fn is_over_another(&self, at: POINT) -> bool {
        if !self.pressed.get() || !(self.can_drag_out.get() || self.is_over_another.get()) {
            return false;
        }
        let mut place = at;
        ClientToScreen(self.handle(), &mut place);
        GetAncestor(WindowFromPoint(place), GA_ROOT) != self.handle()
    }

    /// Whether the system runs a loop of its own around this message.
    pub(crate) fn is_nested(&self) -> bool {
        DEPTH.get() > 1
    }

    /// Asks for a paint, which does a step of our loop inside the system's.
    pub(crate) fn ask_step(&self) {
        RedrawWindow(self.handle(), None, ptr::null_mut(), RDW_INTERNALPAINT);
    }

    fn ask_step_when_nested(&self) {
        let menu = MENU.get();
        if !menu.is_null() {
            post(menu, WM_WAKE);
        } else if self.is_nested() {
            self.ask_step();
        }
    }

    /// A step of our loop inside the system's, and the wait for the next one.
    /// Input ends the wait, and the system takes it before it asks for a paint.
    fn go_on(&self) {
        let rests = program::step_every();
        if rests.are_forever() {
            return;
        }
        rests.sleep(&self.clock);
        if halves(GetQueueStatus(QS_TIMER) as usize).1 != 0 {
            // The system gives a timer only when no paint waits, so a timer of
            // our own asks for the next one, after those that are due now.
            // SAFETY: the timer has no function, so the window gets its message.
            unsafe { SetTimer(self.handle(), STEP_TIMER, 1, ptr::null()) };
        } else {
            self.ask_step();
        }
    }

    /// Our loop for as long as a menu of the system has no message to handle.
    fn go_on_idle(&self) {
        loop {
            let rests = program::step_every();
            if rests.are_forever() {
                return;
            }
            rests.sleep(&self.clock);
            if PeekMessageW(&mut MSG::default(), ptr::null_mut(), 0, 0, PM_NOREMOVE) != 0 {
                // The menu may keep that message for itself, and would not say that it is idle again.
                return post(self.handle(), WM_WAKE);
            }
        }
    }

    /// Ends the loop that the system runs around this message, if there is one.
    pub(crate) fn end_systems_loop(&self) {
        if self.is_nested() {
            post(self.handle(), WM_CANCELMODE);
        }
    }
}

/// Puts a message without arguments at the end of the queue of `window`.
fn post(window: Hwnd, message: u32) {
    // SAFETY: there are no arguments.
    unsafe { PostMessageW(window, message, 0, 0) };
}
