//! The window's view: the AppKit class that takes the events and draws, the
//! state it drives (the Ui, the app, the renderer and the display link), and
//! the drain of the main-thread queue, which runs in the view's Ui.

use std::cell::{Cell, RefCell};
use std::ops::Range;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use objc2::rc::Retained;
use objc2::runtime::{AnyObject, ProtocolObject, Sel};
use objc2::{ClassType, DefinedClass, MainThreadOnly, define_class, msg_send, sel};
use objc2_app_kit::{
    NSApplicationDelegate, NSCursor, NSDragOperation, NSDraggingDestination, NSDraggingInfo, NSEvent,
    NSEventModifierFlags, NSMenuItem, NSPasteboard, NSPasteboardTypeFileURL, NSTextInputClient, NSView,
    NSWindowDelegate, NSWindowOcclusionState, NSWorkspace, NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification,
};
use objc2_core_foundation::CGSize;
use objc2_foundation::{
    MainThreadMarker, NSArray, NSAttributedString, NSAttributedStringKey, NSNotFound, NSNotification, NSObjectProtocol,
    NSPoint, NSRange, NSRangePointer, NSRect, NSRunLoop, NSRunLoopCommonModes, NSSize, NSString, NSTimer, NSURL,
};
use objc2_quartz_core::{CADisplayLink, CAFrameRateRange, CAMetalLayer};
use organza::{Cursor, EditCommand, Event, Key, KeyModifiers, Menu, Point, Rect, Size, Trim, Ui};

use crate::access_element::{Bridge, autorelease};
use crate::glass::Panes;
use crate::keys::{self, Route};
use crate::main_queue::{self, Turn, Window};
use crate::menu;
use crate::renderer::Renderer;
use crate::{App, FrameInfo};
use organza::press;

/// How long a window rests, or is hidden, before it gives memory back. Long
/// enough that a pause in typing or a switch between windows costs nothing.
const REST: Duration = Duration::from_secs(2);

/// What the window drives: the Ui, the app, the renderer and its layer, and
/// the display link and timer that pace the frames.
pub(crate) struct State {
    ui: Ui,
    app: Box<dyn App>,
    renderer: Renderer,
    layer: Retained<CAMetalLayer>,
    link: Option<Retained<CADisplayLink>>,
    timer: Option<Retained<NSTimer>>,
    frames: u64,
    /// The app's menus, whose items the menu bar and the keys run.
    menus: Vec<Menu>,
    /// The system's glass behind the page.
    panes: Panes,
    dark_glass: bool,
    /// Whether some part of the window is on the screen.
    visible: bool,
    /// When the last frame was drawn. None once an idle trim followed it.
    drawn: Option<Instant>,
    /// Set while a hidden window holds nothing to draw with.
    released: bool,
    /// Waits to trim the memory.
    trim: Option<Retained<NSTimer>>,
}

impl State {
    /// Sets whether the glass of the window is dark.
    pub(crate) fn with_dark_glass(mut self, dark: bool) -> State {
        self.dark_glass = dark;
        self
    }

    /// The state of a window that has not drawn a frame yet.
    pub(crate) fn new(
        ui: Ui,
        app: Box<dyn App>,
        renderer: Renderer,
        layer: Retained<CAMetalLayer>,
        menus: Vec<Menu>,
    ) -> State {
        State {
            ui,
            app,
            renderer,
            layer,
            link: None,
            timer: None,
            frames: 0,
            menus,
            panes: Panes::default(),
            dark_glass: false,
            visible: true,
            drawn: None,
            released: false,
            trim: None,
        }
    }
}

#[derive(Default)]
pub(crate) struct ViewIvars {
    state: RefCell<Option<State>>,
    /// The cursor the window shows.
    cursor: Cell<Cursor>,
    /// Set once the window has closed, so `App::closing` runs once.
    closed: Cell<bool>,
    /// Whether Shift is held in the key press that the text system is given now.
    shift: Cell<bool>,
    /// What the system is told about the access tree.
    pub(crate) access: RefCell<Bridge>,
    /// The file paths of the drag over the window, read when it entered.
    files: RefCell<Vec<PathBuf>>,
}

thread_local! {
    /// The window's view, once `run` has made it. Only the main thread has one.
    static WINDOW: RefCell<Option<Retained<OrganzaView>>> = const { RefCell::new(None) };
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "OrganzaView"]
    #[ivars = ViewIvars]
    pub(crate) struct OrganzaView;

    impl OrganzaView {
        #[unsafe(method(isFlipped))]
        fn is_flipped(&self) -> bool {
            true
        }

        /// The view is a container for the page's nodes, not an element itself.
        #[unsafe(method(isAccessibilityElement))]
        fn is_accessibility_element(&self) -> bool {
            false
        }

        #[unsafe(method(accessibilityChildren))]
        fn accessibility_children(&self) -> *mut NSArray {
            autorelease(self.access_children())
        }

        #[unsafe(method(accessibilityHitTest:))]
        fn accessibility_hit_test(&self, point: NSPoint) -> *mut AnyObject {
            autorelease(Some(self.access_hit_test(point)))
        }

        #[unsafe(method(accessibilityFocusedUIElement))]
        fn accessibility_focused_element(&self) -> *mut AnyObject {
            autorelease(Some(self.access_focused()))
        }

        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_first_responder(&self) -> bool {
            true
        }

        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
            true
        }

        #[unsafe(method(step:))]
        fn step(&self, _link: &CADisplayLink) {
            self.frame();
        }

        /// The system's display options changed: reduced motion may have changed with them.
        #[unsafe(method(displayOptionsChanged:))]
        fn display_options_changed(&self, _notification: &NSNotification) {
            self.with_state(|st| st.ui.set_reduced_motion(system_reduces_motion()));
        }

        #[unsafe(method(wake:))]
        fn wake(&self, _timer: &NSTimer) {
            let Ok(mut guard) = self.ivars().state.try_borrow_mut() else { return };
            let Some(st) = guard.as_mut() else { return };
            st.timer = None;
            if let Some(link) = &st.link {
                link.setPaused(false);
            }
        }

        #[unsafe(method(trimMemory:))]
        fn trim_memory(&self, _timer: &NSTimer) {
            let Ok(mut guard) = self.ivars().state.try_borrow_mut() else { return };
            let Some(st) = guard.as_mut() else { return };
            st.trim = None;
            self.trim(st);
        }

        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, event: &NSEvent) {
            let pos = self.position(event);
            self.dispatch(event, Event::MouseMove { pos });
        }

        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            let pos = self.position(event);
            self.dispatch(event, Event::MouseMove { pos });
        }

        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, event: &NSEvent) {
            self.dispatch(event, Event::MouseExit);
        }

        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            let pos = self.position(event);
            self.dispatch(event, Event::MouseDown { pos });
        }

        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            let pos = self.position(event);
            self.dispatch(event, Event::MouseUp { pos });
        }

        #[unsafe(method(scrollWheel:))]
        fn scroll_wheel(&self, event: &NSEvent) {
            let pos = self.position(event);
            let (dx, dy) = (event.scrollingDeltaX(), event.scrollingDeltaY());
            let factor = if event.hasPreciseScrollingDeltas() { 1. } else { 20. };
            let delta = Point { x: -(dx * factor) as f32, y: -(dy * factor) as f32 };
            self.dispatch(event, Event::Scroll { pos, delta });
        }

        #[unsafe(method(flagsChanged:))]
        fn flags_changed(&self, event: &NSEvent) {
            let held = keys::held(event.modifierFlags());
            self.act(|ui| ui.set_modifiers(held));
        }

        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            self.route_key(event, &event_key(event));
        }

        /// Asked before the main menu. A key that is the shortcut of an app
        /// item, enabled or not, takes the keyDown path and is not left to the
        /// menu, so an item runs by its shortcut only through this view.
        #[unsafe(method(performKeyEquivalent:))]
        fn perform_key_equivalent(&self, event: &NSEvent) -> bool {
            if let Some(command) = self.shortcut_command(event) {
                self.edit(command);
                return true.into();
            }
            let key = event_key(event);
            if !self.has_app_shortcut(&key) {
                return false.into();
            }
            self.route_key(event, &key);
            true
        }

        #[unsafe(method(cut:))]
        fn cut(&self, _sender: Option<&AnyObject>) {
            self.edit(EditCommand::Cut);
        }

        #[unsafe(method(copy:))]
        fn copy(&self, _sender: Option<&AnyObject>) {
            self.edit(EditCommand::Copy);
        }

        #[unsafe(method(paste:))]
        fn paste(&self, _sender: Option<&AnyObject>) {
            self.edit(EditCommand::Paste);
        }

        #[unsafe(method(selectAll:))]
        fn select_all(&self, _sender: Option<&AnyObject>) {
            self.edit(EditCommand::SelectAll);
        }

        #[unsafe(method(undo:))]
        fn undo(&self, _sender: Option<&AnyObject>) {
            self.edit(EditCommand::Undo);
        }

        #[unsafe(method(redo:))]
        fn redo(&self, _sender: Option<&AnyObject>) {
            self.edit(EditCommand::Redo);
        }

        /// The Edit items are enabled only while a text input has focus, and
        /// Undo and Redo only when the focused input can undo or redo. Copy
        /// and Select All are also enabled while text of the page is selected.
        #[unsafe(method(validateMenuItem:))]
        fn validate_menu_item(&self, item: &NSMenuItem) -> bool {
            let action = item.action().and_then(|sel| sel.name().to_str().ok()).unwrap_or_default();
            if action == "organzaMenuItem:" {
                return self.app_item_enabled(item.tag()).into();
            }
            let page_edit = match action {
                "copy:" => self.takes_edit(&EditCommand::Copy),
                "selectAll:" => self.takes_edit(&EditCommand::SelectAll),
                _ => false,
            };
            if page_edit {
                return true.into();
            }
            let (can_undo, can_redo) = self.undo_redo_state();
            menu::item_enabled(action, self.is_editing(), can_undo, can_redo)
        }

        /// Runs the app's menu item that the menu bar chose, by its tag.
        #[unsafe(method(organzaMenuItem:))]
        fn organza_menu_item(&self, item: &NSMenuItem) {
            self.run_app_item(item.tag());
        }

        #[unsafe(method(setFrameSize:))]
        fn set_frame_size(&self, size: NSSize) {
            let _: () = unsafe { msg_send![super(self), setFrameSize: size] };
            self.resized();
        }

        #[unsafe(method(viewDidChangeBackingProperties))]
        fn backing_changed(&self) {
            self.resized();
        }
    }

    unsafe impl NSObjectProtocol for OrganzaView {}

    unsafe impl NSTextInputClient for OrganzaView {
        #[unsafe(method(insertText:replacementRange:))]
        unsafe fn insert_text_replacement_range(&self, string: &AnyObject, replacement: NSRange) {
            let text = plain_text(string);
            self.act(|ui| {
                select_replacement(ui, replacement);
                ui.edit(EditCommand::Insert(text));
            });
        }

        #[unsafe(method(doCommandBySelector:))]
        unsafe fn do_command_by_selector(&self, selector: Sel) {
            let name = selector.name().to_str().unwrap_or_default();
            if let Some(key) = keys::key_for_selector(name) {
                // During a composition, Escape only ends it, and the text stays, as the input system does.
                if self.is_composing() {
                    self.act(|ui| {
                        ui.edit(EditCommand::Unmark);
                    });
                } else {
                    self.act(|ui| {
                        ui.key(&key);
                    });
                }
            } else if let Some(command) = keys::command_for_selector(name) {
                // AppKit has one selector for Enter with and without Shift.
                let line_break = command == EditCommand::Enter && self.ivars().shift.get();
                self.edit(if line_break { EditCommand::LineBreak } else { command });
            }
        }

        #[unsafe(method(setMarkedText:selectedRange:replacementRange:))]
        unsafe fn set_marked_text(&self, string: &AnyObject, selected: NSRange, replacement: NSRange) {
            let text = plain_text(string);
            let start = keys::utf16_to_byte(&text, selected.location);
            let end = keys::utf16_to_byte(&text, selected.location.saturating_add(selected.length));
            self.act(|ui| {
                // A replacement range only replaces text when no composition is under way.
                if ui.focused().and_then(|id| ui.input_marked(id)).is_none() {
                    select_replacement(ui, replacement);
                }
                ui.edit(EditCommand::Mark { text, selected: start..end });
            });
        }

        #[unsafe(method(unmarkText))]
        fn unmark_text(&self) {
            self.edit(EditCommand::Unmark);
        }

        #[unsafe(method(selectedRange))]
        fn selected_range(&self) -> NSRange {
            self.focused_input().map_or_else(no_range, |f| utf16_range(&f.text, f.selection))
        }

        #[unsafe(method(markedRange))]
        fn marked_range(&self) -> NSRange {
            self.focused_input().and_then(|f| f.marked.map(|m| utf16_range(&f.text, m))).unwrap_or_else(no_range)
        }

        #[unsafe(method(hasMarkedText))]
        fn has_marked_text(&self) -> bool {
            self.focused_input().is_some_and(|f| f.marked.is_some())
        }

        /// Nil: the input has no attributed text to give.
        #[unsafe(method(attributedSubstringForProposedRange:actualRange:))]
        unsafe fn attributed_substring(&self, _range: NSRange, _actual: NSRangePointer) -> *mut NSAttributedString {
            std::ptr::null_mut()
        }

        /// An empty array, autoreleased as AppKit expects.
        #[unsafe(method(validAttributesForMarkedText))]
        fn valid_attributes(&self) -> *mut NSArray<NSAttributedStringKey> {
            Retained::autorelease_return(NSArray::new())
        }

        #[unsafe(method(firstRectForCharacterRange:actualRange:))]
        unsafe fn first_rect(&self, range: NSRange, actual: NSRangePointer) -> NSRect {
            if !actual.is_null() {
                unsafe { *actual = range };
            }
            self.caret_on_screen()
        }

        #[unsafe(method(characterIndexForPoint:))]
        fn character_index(&self, _point: NSPoint) -> usize {
            NSNotFound as usize
        }
    }

    /// Finder file drags. The copy badge shows only over a node that takes
    /// the files; a drop hands their paths to the page in the order given.
    unsafe impl NSDraggingDestination for OrganzaView {
        #[unsafe(method(draggingEntered:))]
        fn dragging_entered(&self, sender: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
            self.ivars().files.replace(dropped_files(&sender.draggingPasteboard()));
            self.files_at(sender)
        }

        #[unsafe(method(draggingUpdated:))]
        fn dragging_updated(&self, sender: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
            self.files_at(sender)
        }

        #[unsafe(method(draggingExited:))]
        fn dragging_exited(&self, _sender: Option<&ProtocolObject<dyn NSDraggingInfo>>) {
            self.ivars().files.take();
            self.act(|ui| ui.files_exit());
        }

        #[unsafe(method(performDragOperation:))]
        fn perform_drag_operation(&self, sender: &ProtocolObject<dyn NSDraggingInfo>) -> bool {
            let pos = self.drag_position(sender);
            let files = self.ivars().files.take();
            let mut took = false;
            self.act(|ui| took = ui.files_drop(pos, files));
            took
        }
    }

    unsafe impl NSWindowDelegate for OrganzaView {
        /// The window was covered, minimized or hidden, or it can be seen again.
        #[unsafe(method(windowDidChangeOcclusionState:))]
        fn window_did_change_occlusion(&self, _notification: &NSNotification) {
            let visible =
                self.window().is_none_or(|w| w.occlusionState().contains(NSWindowOcclusionState::Visible));
            self.set_visible(visible);
        }

        /// The keyboard went to another window, and the release of the modifier keys with it.
        #[unsafe(method(windowDidResignKey:))]
        fn window_did_resign_key(&self, _notification: &NSNotification) {
            self.act(|ui| ui.set_modifiers(KeyModifiers::default()));
        }

        #[unsafe(method(windowWillClose:))]
        fn window_will_close(&self, _notification: &NSNotification) {
            self.run_closing();
            std::process::exit(0);
        }
    }

    unsafe impl NSApplicationDelegate for OrganzaView {
        /// Quit ends the app through here, so `App::closing` runs on Quit too.
        #[unsafe(method(applicationWillTerminate:))]
        fn application_will_terminate(&self, _notification: &NSNotification) {
            self.run_closing();
        }
    }
);

#[cfg(test)]
impl OrganzaView {
    /// Gives the view its state, for the tests that ask it questions.
    pub(crate) fn install(&self, state: State) {
        self.ivars().state.replace(Some(state));
    }

    /// Holds the state borrowed, as a request during a frame finds it.
    pub(crate) fn hold_state(&self) -> std::cell::RefMut<'_, Option<State>> {
        self.ivars().state.borrow_mut()
    }
}

/// Unpauses the display link when the Ui wants a frame.
fn wake_link(st: &State) {
    if st.visible
        && st.ui.wants_frame()
        && let Some(link) = &st.link
    {
        link.setPaused(false);
    }
}

/// Drains the [`crate::on_main`] jobs in order, on the main thread, into the
/// window's Ui.
pub(crate) fn drain_main_queue() {
    let view = WINDOW.with(|w| w.borrow().clone());
    let window = match &view {
        None => Window::Pending,
        Some(view) if view.ivars().closed.get() => Window::Closed,
        Some(_) => Window::Open,
    };
    // Only the jobs queued before this drain run now. A job queued by a job
    // waits for the next drain, so a job that queues jobs cannot hold the loop.
    let mut budget = main_queue::len();
    while budget > 0 {
        budget -= 1;
        let Some(job) = main_queue::pop() else { return };
        let busy = view.as_ref().is_some_and(|view| view.ivars().state.try_borrow_mut().is_err());
        match (main_queue::turn(window, busy), &view) {
            (Turn::Run, Some(view)) => view.act(job),
            (Turn::PostAgain, _) => {
                main_queue::put_back(job);
                main_queue::schedule();
                return;
            }
            (Turn::Wait, _) => {
                main_queue::put_back(job);
                return;
            }
            _ => {
                main_queue::clear();
                return;
            }
        }
    }
}

/// The key of a key press event, as [`Key`] names it.
fn event_key(event: &NSEvent) -> Key {
    let chars = event.charactersIgnoringModifiers().map(|c| c.to_string());
    keys::organza_key(chars.as_deref().unwrap_or(""), event.keyCode(), event.modifierFlags())
}

/// The paths of the file URLs on a pasteboard, in the order it holds them.
/// Other URLs, such as web links, are left out.
fn dropped_files(pasteboard: &NSPasteboard) -> Vec<PathBuf> {
    let classes = NSArray::from_slice(&[NSURL::class()]);
    // SAFETY: the class array holds only NSURL, and no options are given.
    let objects = unsafe { pasteboard.readObjectsForClasses_options(&classes, None) };
    let Some(objects) = objects else { return Vec::new() };
    objects
        .iter()
        .filter_map(|o| o.downcast_ref::<NSURL>().filter(|url| url.isFileURL()).and_then(NSURL::path))
        .map(|p| PathBuf::from(p.to_string()))
        .collect()
}

/// Whether the system asks for less motion: the Reduce Motion setting.
fn system_reduces_motion() -> bool {
    NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion()
}

/// Shows the system cursor of a organza cursor.
fn show_cursor(cursor: Cursor) {
    match cursor {
        Cursor::Default => NSCursor::arrowCursor().set(),
        Cursor::Pointer => NSCursor::pointingHandCursor().set(),
        Cursor::Text => NSCursor::IBeamCursor().set(),
        Cursor::Crosshair => NSCursor::crosshairCursor().set(),
        Cursor::Grab => NSCursor::openHandCursor().set(),
        Cursor::Grabbing => NSCursor::closedHandCursor().set(),
        Cursor::NotAllowed => NSCursor::operationNotAllowedCursor().set(),
        Cursor::ResizeX => NSCursor::columnResizeCursor().set(),
        Cursor::ResizeY => NSCursor::rowResizeCursor().set(),
    }
}

impl OrganzaView {
    /// A view of `frame` with no state yet. It takes file drags from the Finder.
    pub(crate) fn new(mtm: MainThreadMarker, frame: NSRect) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(ViewIvars::default());
        let view: Retained<Self> = unsafe { msg_send![super(this), initWithFrame: frame] };
        view.registerForDraggedTypes(&NSArray::from_slice(&[unsafe { NSPasteboardTypeFileURL }]));
        view
    }

    /// The copy badge for the files over the window at the drag's place:
    /// copy when a node takes them, none otherwise. The paths were read when
    /// the drag entered.
    fn files_at(&self, sender: &ProtocolObject<dyn NSDraggingInfo>) -> NSDragOperation {
        let pos = self.drag_position(sender);
        let files = self.ivars().files.borrow().clone();
        let mut accepted = false;
        self.act(|ui| accepted = ui.files_over(pos, &files));
        if accepted { NSDragOperation::Copy } else { NSDragOperation::None }
    }

    /// Where a drag is, in the view's coordinates.
    fn drag_position(&self, sender: &ProtocolObject<dyn NSDraggingInfo>) -> Point {
        let p = self.convertPoint_fromView(sender.draggingLocation(), None);
        Point { x: p.x as f32, y: p.y as f32 }
    }

    /// Gives the view its state, starts its display link paused until a frame
    /// is wanted, and makes it the window's view for [`drain_main_queue`].
    /// `max_fps` caps the link's rate below the display's.
    pub(crate) fn start(view: &Retained<Self>, state: State, max_fps: Option<f32>) {
        view.ivars().state.replace(Some(state));
        if let Some(st) = view.ivars().state.borrow_mut().as_mut() {
            st.ui.set_reduced_motion(system_reduces_motion());
        }
        let center = NSWorkspace::sharedWorkspace().notificationCenter();
        // SAFETY: the view outlives the window, and the selector is the one `displayOptionsChanged:` defines.
        unsafe {
            center.addObserver_selector_name_object(
                view,
                sel!(displayOptionsChanged:),
                Some(NSWorkspaceAccessibilityDisplayOptionsDidChangeNotification),
                None,
            )
        };
        let link = unsafe { view.displayLinkWithTarget_selector(view, sel!(step:)) };
        if let Some(fps) = max_fps {
            link.setPreferredFrameRateRange(CAFrameRateRange { minimum: fps, maximum: fps, preferred: fps });
        }
        unsafe { link.addToRunLoop_forMode(&NSRunLoop::mainRunLoop(), NSRunLoopCommonModes) };
        if let Some(st) = view.ivars().state.borrow_mut().as_mut() {
            st.link = Some(link);
        }
        WINDOW.with(|w| *w.borrow_mut() = Some(view.clone()));
    }

    fn position(&self, event: &NSEvent) -> Point {
        let p = self.convertPoint_fromView(event.locationInWindow(), None);
        Point { x: p.x as f32, y: p.y as f32 }
    }

    fn with_state(&self, f: impl FnOnce(&mut State)) {
        let Ok(mut guard) = self.ivars().state.try_borrow_mut() else { return };
        let Some(st) = guard.as_mut() else { return };
        f(st);
        wake_link(st);
        if !st.visible {
            // No frame comes to clean up after what changed.
            self.trim_in(st, REST);
        }
    }

    /// Runs `App::closing` once. Later calls to [`crate::on_main`] are dropped. The
    /// flag is set only when `closing` ran, so a call skipped because the
    /// state was borrowed can still run.
    fn run_closing(&self) {
        if self.ivars().closed.get() {
            return;
        }
        let mut ran = false;
        self.with_state(|st| {
            st.app.closing(&mut st.ui);
            ran = true;
        });
        if ran {
            self.ivars().closed.set(true);
        }
    }

    /// Gives `event` to the page, with the modifiers held in the system's event `from`.
    fn dispatch(&self, from: &NSEvent, event: Event) {
        let held = keys::held(from.modifierFlags());
        self.act(|ui| {
            ui.set_modifiers(held);
            ui.dispatch(event);
        });
    }

    /// Runs `f` on the state, as an event does: the Ui is advanced to now and
    /// the cursor is updated afterwards. Returns whether the focus left the
    /// input it was on.
    fn update(&self, f: impl FnOnce(&mut State)) -> bool {
        let mut lost = false;
        self.with_state(|st| {
            let before = st.ui.focused();
            // A hover that starts a transition begins at the time now, not at the last frame.
            st.ui.advance_to(Instant::now());
            f(st);
            lost = before.is_some() && st.ui.focused() != before;
            self.refresh_cursor(&st.ui);
        });
        lost
    }

    /// Shows the pointer shape of the Ui when it differs from the one shown.
    fn refresh_cursor(&self, ui: &Ui) {
        let cursor = ui.cursor();
        if cursor != self.ivars().cursor.get() {
            self.ivars().cursor.set(cursor);
            show_cursor(cursor);
        }
    }

    /// [`Self::update`] on the Ui, and then the end of a composition that lost its input.
    pub(crate) fn act(&self, f: impl FnOnce(&mut Ui)) {
        self.settled(self.update(|st| f(&mut st.ui)));
    }

    /// Ends the composition of an input that lost the focus (`lost_input`), and syncs the access tree.
    fn settled(&self, lost_input: bool) {
        if lost_input {
            self.discard_composition();
        }
        self.sync_access();
    }

    /// Sends a key press the way the text system, the Ui and the app are
    /// ordered for it: typed into a focused input, or else given to the Ui
    /// and then the app and the menus.
    fn route_key(&self, event: &NSEvent, key: &Key) {
        match keys::route(self.is_editing(), key) {
            Route::TextSystem => self.interpret(event),
            Route::UiThenText => {
                if !self.ui_key(key) {
                    self.interpret(event);
                }
            }
            Route::Ui => {
                self.press_key(key);
            }
        }
    }

    /// Whether some app item has `key` as its shortcut, enabled or not.
    fn has_app_shortcut(&self, key: &Key) -> bool {
        self.read_state(|st| organza::menu::has_shortcut(&st.menus, key)).unwrap_or(false)
    }

    /// Gives a key to the Ui. Returns whether the Ui used it.
    fn ui_key(&self, key: &Key) -> bool {
        let mut used = false;
        self.act(|ui| used = ui.key(key));
        used
    }

    /// Gives a key to the Ui, then to the app, as [`press`] does. Returns
    /// whether one of them used it.
    fn press_key(&self, key: &Key) -> bool {
        let mut used = false;
        self.settled(self.update(|st| used = press(&mut st.ui, st.app.as_mut(), &st.menus, key)));
        used
    }

    /// Hands a key press to AppKit's text system, which types it into the
    /// focused input. The system answers through the text input client, which
    /// borrows the state, so no borrow is held here.
    fn interpret(&self, event: &NSEvent) {
        self.ivars().shift.set(event.modifierFlags().contains(NSEventModifierFlags::Shift));
        self.interpretKeyEvents(&NSArray::from_slice(&[event]));
        self.ivars().shift.set(false);
    }

    fn edit(&self, command: EditCommand) {
        self.act(|ui| {
            ui.edit(command);
        });
    }

    /// Tells the input system to drop its composition. AppKit calls back into
    /// the view from here, so no borrow of the state may be held.
    fn discard_composition(&self) {
        if let Some(context) = self.inputContext() {
            context.discardMarkedText();
        }
    }

    /// Reads the Ui, if the state is free.
    pub(crate) fn read_ui<R>(&self, f: impl FnOnce(&Ui) -> R) -> Option<R> {
        self.read_state(|st| f(&st.ui))
    }

    /// Reads the state, if it is free.
    fn read_state<R>(&self, f: impl FnOnce(&State) -> R) -> Option<R> {
        let guard = self.ivars().state.try_borrow().ok()?;
        guard.as_ref().map(f)
    }

    /// Whether the app's menu item with `tag` is enabled now.
    fn app_item_enabled(&self, tag: isize) -> bool {
        self.read_state(|st| menu::app_item(&st.menus, tag).is_some_and(|item| item.is_enabled(&st.ui)))
            .unwrap_or(false)
    }

    /// Runs the app's menu item with `tag` once with the Ui, and draws the change.
    fn run_app_item(&self, tag: isize) {
        self.settled(self.update(|st| {
            if let Some(item) = menu::app_item(&st.menus, tag) {
                item.run(&mut st.ui);
            }
        }));
    }

    /// The edit that a Command shortcut makes in the focused input, or in the
    /// text selected on the page, if the event is one. Shortcuts with Control or Option are not edits.
    fn shortcut_command(&self, event: &NSEvent) -> Option<EditCommand> {
        let flags = event.modifierFlags();
        let command = flags.contains(NSEventModifierFlags::Command)
            && !flags.intersects(NSEventModifierFlags::Control | NSEventModifierFlags::Option);
        if !command {
            return None;
        }
        let chars = event.charactersIgnoringModifiers()?;
        keys::shortcut_command(
            &keys::shortcut_key(chars.to_string(), event.keyCode()),
            flags.contains(NSEventModifierFlags::Shift),
        )
        .filter(|command| self.takes_edit(command))
    }

    /// Whether the page has something to do for `command` now. See [`Ui::takes_edit`].
    fn takes_edit(&self, command: &EditCommand) -> bool {
        self.read_ui(|ui| ui.takes_edit(command)).unwrap_or(false)
    }

    /// Whether the focused input can undo, and whether it can redo.
    fn undo_redo_state(&self) -> (bool, bool) {
        self.read_ui(|ui| ui.focused_input().map_or((false, false), |id| (ui.can_undo(id), ui.can_redo(id))))
            .unwrap_or((false, false))
    }

    /// Whether the focused input has a composition under way.
    fn is_composing(&self) -> bool {
        self.read_ui(|ui| ui.focused_input().and_then(|id| ui.input_marked(id)).is_some()).unwrap_or(false)
    }

    fn is_editing(&self) -> bool {
        self.read_ui(|ui| ui.focused_input().is_some()).unwrap_or(false)
    }

    /// The text and the selection of the focused input, as the input system reads them.
    fn focused_input(&self) -> Option<Focused> {
        self.read_ui(|ui| {
            let id = ui.focused_input()?;
            Some(Focused {
                text: ui.input_text(id)?.to_string(),
                selection: ui.input_selection(id)?,
                marked: ui.input_marked(id),
                caret: ui.caret_rect(id),
            })
        })
        .flatten()
    }

    /// The caret of the focused input, in screen coordinates, so the candidate window opens under it.
    fn caret_on_screen(&self) -> NSRect {
        let Some(caret) = self.focused_input().and_then(|f| f.caret) else { return NSRect::ZERO };
        let in_window = self.convertRect_toView(ns_rect(caret), None);
        self.window().map_or(in_window, |window| window.convertRectToScreen(in_window))
    }

    fn scale(&self) -> f64 {
        self.window().map_or(1., |w| w.backingScaleFactor())
    }

    fn resized(&self) {
        let bounds = self.bounds();
        let scale = self.scale();
        self.with_state(|st| {
            st.layer.setContentsScale(scale);
            // The targets of a hidden window are made again when it is shown.
            if !st.released {
                st.layer.setDrawableSize(pixel_size(bounds, scale));
            }
            st.ui.set_viewport(Size { w: bounds.size.width as f32, h: bounds.size.height as f32 }, scale as f32);
        });
    }

    fn frame(&self) {
        self.settled(self.draw_frame());
    }

    /// Runs one frame and draws it. Returns whether the focus left its input.
    fn draw_frame(&self) -> bool {
        let Ok(mut guard) = self.ivars().state.try_borrow_mut() else { return false };
        let Some(st) = guard.as_mut() else { return false };
        let before = st.ui.focused();
        self.tick(st);
        before.is_some() && st.ui.focused() != before
    }

    fn tick(&self, st: &mut State) {
        st.frames += 1;
        let info = FrameInfo { frame: st.frames, time: Instant::now() };
        st.ui.advance_to(info.time);
        st.app.frame(&mut st.ui, &info);
        let tick = st.ui.take_tick() && st.visible;
        if !st.ui.wants_frame() || !st.visible {
            if tick {
                return;
            }
            let wake = st.ui.take_wake();
            if let Some(link) = &st.link {
                link.setPaused(true);
            }
            if let Some(old) = st.timer.take() {
                old.invalidate();
            }
            if let Some(at) = wake {
                let delay = at.saturating_duration_since(Instant::now()).as_secs_f64();
                // SAFETY: `wake:` is a method of this view that takes the timer.
                st.timer = Some(unsafe { self.timer(delay, sel!(wake:)) });
            }
            if st.drawn.is_some() {
                self.trim_in(st, REST);
            }
            return;
        }
        if no_pixels(st.ui.viewport()) {
            return;
        }
        st.ui.prepare();
        let panels = st.ui.glass_panels();
        st.panes.sync(self, &panels, st.dark_glass);
        st.layer.setOpaque(panels.is_empty());
        st.renderer.set_see_through(!panels.is_empty());
        st.renderer.draw(&st.ui, &st.layer);
        st.drawn = Some(Instant::now());
        self.refresh_cursor(&st.ui);
    }

    /// A timer that calls `selector` of this view once, `delay` seconds from now.
    ///
    /// # Safety
    ///
    /// `selector` names a method of this view that takes an `NSTimer`.
    unsafe fn timer(&self, delay: f64, selector: Sel) -> Retained<NSTimer> {
        // SAFETY: the view outlives its timers: the window keeps it until the process exits.
        let timer = unsafe {
            NSTimer::timerWithTimeInterval_target_selector_userInfo_repeats(delay, self, selector, None, false)
        };
        unsafe { NSRunLoop::mainRunLoop().addTimer_forMode(&timer, NSRunLoopCommonModes) };
        timer
    }

    /// Looks `delay` from now whether there is memory to give back, unless a
    /// look is due already.
    fn trim_in(&self, st: &mut State, delay: Duration) {
        if st.trim.is_none() {
            // SAFETY: `trimMemory:` is a method of this view that takes the timer.
            st.trim = Some(unsafe { self.timer(delay.as_secs_f64(), sel!(trimMemory:)) });
        }
    }

    /// Gives memory back: all that can be made again when the window is
    /// hidden, and the spare parts when it has rested. A window that drew a
    /// moment ago is looked at again later, and one that still draws when it stops.
    fn trim(&self, st: &mut State) {
        if !st.visible {
            st.ui.trim_memory(Trim::Hidden);
            st.renderer.trim(Trim::Hidden);
            // The system shows the last frame until the next one: only the spare targets go.
            st.layer.setDrawableSize(CGSize { width: 1., height: 1. });
            (st.released, st.drawn) = (true, None);
            return return_free_pages();
        }
        let Some(drawn) = st.drawn.filter(|_| !st.ui.wants_frame()) else { return };
        let rested = drawn.elapsed();
        if rested < REST {
            return self.trim_in(st, REST - rested);
        }
        st.ui.trim_memory(Trim::Idle);
        st.renderer.trim(Trim::Idle);
        st.drawn = None;
        return_free_pages();
    }

    /// The window can be seen, or no longer. A hidden one stops drawing and
    /// gives its memory back soon; one that is shown again draws at once.
    fn set_visible(&self, visible: bool) {
        let (bounds, scale) = (self.bounds(), self.scale());
        self.with_state(|st| {
            st.visible = visible;
            if !visible {
                // `with_state` plans the trim, counted from now.
                if let Some(timer) = st.trim.take() {
                    timer.invalidate();
                }
            } else if std::mem::take(&mut st.released) {
                st.layer.setDrawableSize(pixel_size(bounds, scale));
                st.ui.request_frame();
            }
        });
    }
}

/// The size in device pixels of a view of `bounds` at `scale`.
fn pixel_size(bounds: NSRect, scale: f64) -> CGSize {
    CGSize { width: (bounds.size.width * scale).round(), height: (bounds.size.height * scale).round() }
}

/// Asks the allocator to hand the pages that hold nothing back to the system.
/// It keeps them otherwise, and they count as the app's memory.
fn return_free_pages() {
    unsafe extern "C" {
        fn malloc_zone_pressure_relief(zone: *mut std::ffi::c_void, goal: usize) -> usize;
    }
    // SAFETY: a null zone means every zone, and a goal of 0 means as much as there is. It frees no live block.
    unsafe { malloc_zone_pressure_relief(std::ptr::null_mut(), 0) };
}

/// Whether a window of this size has no area to draw into.
fn no_pixels(size: Size) -> bool {
    size.w <= 0. || size.h <= 0.
}

/// The focused input, as the input system reads it.
struct Focused {
    text: String,
    selection: Range<usize>,
    marked: Option<Range<usize>>,
    caret: Option<Rect>,
}

/// The text of an `NSString` or an `NSAttributedString`, as AppKit passes text.
fn plain_text(object: &AnyObject) -> String {
    if let Some(text) = object.downcast_ref::<NSString>() {
        text.to_string()
    } else if let Some(text) = object.downcast_ref::<NSAttributedString>() {
        text.string().to_string()
    } else {
        String::new()
    }
}

/// Selects the focused input's text in the UTF-16 `range` that AppKit gives
/// as a replacement. Nothing is selected for AppKit's "no range", and nothing
/// is selected for the marked text itself: the insert or mark that follows
/// replaces it anyway, and selecting it would end the composition.
fn select_replacement(ui: &mut Ui, range: NSRange) {
    if range.location == NSNotFound as usize {
        return;
    }
    let Some(id) = ui.focused_input() else { return };
    let Some(bytes) = ui.input_text(id).map(|text| {
        keys::utf16_to_byte(text, range.location)
            ..keys::utf16_to_byte(text, range.location.saturating_add(range.length))
    }) else {
        return;
    };
    if ui.input_marked(id) == Some(bytes.clone()) {
        return;
    }
    ui.set_input_selection(id, bytes);
}

/// AppKit's "no range": a location of NSNotFound and a length of 0.
fn no_range() -> NSRange {
    NSRange { location: NSNotFound as usize, length: 0 }
}

/// The UTF-16 range of the bytes `bytes` in `text`.
fn utf16_range(text: &str, bytes: Range<usize>) -> NSRange {
    let start = keys::byte_to_utf16(text, bytes.start);
    NSRange { location: start, length: keys::byte_to_utf16(text, bytes.end) - start }
}

fn ns_rect(rect: Rect) -> NSRect {
    NSRect::new(NSPoint::new(rect.x as f64, rect.y as f64), NSSize::new(rect.w as f64, rect.h as f64))
}

#[cfg(test)]
mod tests {
    use objc2_foundation::MainThreadMarker;
    use organza::text::FakeText;
    use organza::{div, size};

    use super::*;

    /// Asks for one wake time and for the next frame, in every frame.
    struct WakeWhileDrawing(Instant);

    impl App for WakeWhileDrawing {
        fn frame(&mut self, ui: &mut Ui, _info: &FrameInfo) {
            ui.wake_at(self.0);
            ui.request_frame();
        }
    }

    #[test]
    fn a_new_view_takes_file_url_drags_from_the_finder() {
        // SAFETY: the test makes a view only to read its registration, with no window and no event loop.
        let mtm = unsafe { MainThreadMarker::new_unchecked() };
        let view = OrganzaView::new(mtm, NSRect::new(NSPoint::new(0., 0.), NSSize::new(800., 600.)));
        let types = view.registeredDraggedTypes();
        let file_url = unsafe { NSPasteboardTypeFileURL };
        assert!(types.iter().any(|t| t.isEqualToString(file_url)), "the view registers the file URL type");
    }

    #[test]
    fn a_wake_asked_in_a_frame_that_draws_stays_in_the_ui() {
        // SAFETY: the test makes a view only to run a frame on it, with no window and no event loop.
        let mtm = unsafe { MainThreadMarker::new_unchecked() };
        let view = OrganzaView::new(mtm, NSRect::new(NSPoint::new(0., 0.), NSSize::new(800., 600.)));
        let wake = Instant::now() + std::time::Duration::from_secs(3600);
        let ui = Ui::new(Box::new(FakeText::default()), size(800., 600.), 1., div().size_full());
        let renderer = Renderer::new().expect("a Metal device");
        view.install(State::new(ui, Box::new(WakeWhileDrawing(wake)), renderer, CAMetalLayer::new(), Vec::new()));
        let mut guard = view.hold_state();
        let st = guard.as_mut().expect("the state");
        view.tick(st);
        assert_eq!(st.ui.take_wake(), Some(wake), "the wake waits for the frame that draws nothing");
    }
}
