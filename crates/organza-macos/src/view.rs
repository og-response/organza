//! The window's view: the AppKit class that takes the events and draws, and the
//! state it drives (the Ui, the app, the renderer and the display link).

use std::cell::{Cell, RefCell};
use std::iter;
use std::ops::Range;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use organza::press;
use organza::{
    Corners, Cursor, EditCommand, Event, GlassPanel, Key, KeyModifiers, Menu, Point, PointerButton, Rect, Size, Trim,
    Ui, WindowCommand, WindowId,
};
use organza_shell::queue;

use crate::access_element::Bridge;
use crate::clipboard::files_on;
use crate::file_dialog;
use crate::files_out;
use crate::glass::Panes;
use crate::keys::{self, Route};
use crate::menu;
use crate::notifications;
use crate::program::{self, Kept};
use crate::renderer::Renderer;
use crate::sys::appkit::{
    self, NSApplication, NSCursor, NSDragOperation, NSDraggingContext, NSDraggingInfo, NSDraggingSession, NSEvent,
    NSEventModifierFlags, NSImage, NSMenuItem, NSView, NSWindow, NSWindowOcclusionState, NSWindowStyleMask,
    NSWorkspace,
};
use crate::sys::dispatch::on_main_queue;
use crate::sys::foundation::{
    NSArray, NSAttributedString, NSNotification, NSNotificationCenter, NSRunLoop, NSString, NSTimer,
    run_loop_common_modes,
};
use crate::sys::geometry::{CAFrameRateRange, CGPoint, CGRect, CGSize, NOT_FOUND, NSRange};
use crate::sys::quartz::{CADisplayLink, CAMetalDisplayLink, CAMetalDisplayLinkUpdate, CAMetalDrawable, CAMetalLayer};
use crate::sys::runtime::ObjectType;
use crate::sys::subclass::Subclass;
use crate::sys::{MainThreadMarker, Object, Retained, Sel, messages, selector, subclass};
use crate::{App, FrameInfo, window_buttons};

/// How long a window rests, or is hidden, before it gives memory back. Long
/// enough that a pause in typing or a switch between windows costs nothing.
const REST: Duration = Duration::from_secs(2);

/// How many frames in a row the view's display link draws before Metal's own link takes over. That one wakes the
/// program about once for a frame, where the view's does up to four times. It has its price in memory and it owns the
/// layer's textures, so it is there for an animation that goes on and not for a hover.
const STEADY: u32 = 30;

/// What the window drives: the Ui, the app, the renderer and its layer, and
/// the display link and timer that pace the frames.
pub(crate) struct State {
    pub(crate) ui: Ui,
    app: Box<dyn App>,
    renderer: Renderer,
    layer: Retained<CAMetalLayer>,
    link: Option<Retained<CADisplayLink>>,
    /// Paces the frames in place of `link` while an animation goes on. No one may ask the layer for a texture as long
    /// as this exists: the system throws an exception then.
    steady_link: Option<Retained<CAMetalDisplayLink>>,
    /// The texture that `steady_link` gave for the frame that is drawn now.
    given: Option<Retained<CAMetalDrawable>>,
    /// How many frames were drawn since the display link last stopped.
    in_a_row: u32,
    max_fps: Option<f32>,
    /// Runs the next frame at its time while the link is paused.
    timer: Option<(Instant, Retained<NSTimer>)>,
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
    /// The size of the view in points and its scale, without the zoom of the page.
    size: Size,
    scale: f32,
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
            size: ui.viewport(),
            scale: ui.scale(),
            ui,
            app,
            renderer,
            layer,
            link: None,
            steady_link: None,
            given: None,
            in_a_row: 0,
            max_fps: None,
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

    /// Stops the display link, or lets it run a frame at every refresh.
    fn set_paused(&mut self, paused: bool) {
        if paused {
            self.end_steady();
            self.in_a_row = 0;
        }
        if let Some(link) = &self.link
            && self.steady_link.is_none()
        {
            link.set_paused(paused);
        }
    }

    /// Gives the pace of the frames back to the view's display link, which goes on if it was running.
    fn end_steady(&mut self) {
        self.given = None;
        if let Some(steady) = self.steady_link.take() {
            self.in_a_row = 0;
            steady.invalidate();
            if let Some(link) = &self.link {
                link.set_paused(false);
            }
        }
    }

    /// Counts a frame that was drawn, and has Metal's link pace the next ones once there were [`STEADY`] in a row.
    fn count_frame(&mut self, view: &OrganzaView) {
        self.in_a_row = self.in_a_row.saturating_add(1);
        if self.in_a_row < STEADY || self.steady_link.is_some() || !CAMetalDisplayLink::is_there() {
            return;
        }
        let Some(link) = &self.link else { return };
        link.set_paused(true);
        let steady = CAMetalDisplayLink::for_layer(&self.layer);
        // SAFETY: the view defines the method. The link does not keep it, and ends with the state that the view has.
        unsafe { steady.set_delegate(Some(view.as_object())) };
        // The same delay from a frame to the screen as with the view's link.
        steady.set_preferred_latency(1.);
        if let Some(fps) = self.max_fps {
            steady.set_preferred_rate(one_rate(fps));
        }
        steady.add_to(&NSRunLoop::main(), run_loop_common_modes());
        self.steady_link = Some(steady);
    }
}

/// What a view has of its own, inside the object.
#[derive(Default)]
pub(crate) struct ViewState {
    state: RefCell<Option<State>>,
    /// The cursor the window shows.
    cursor: Cell<Cursor>,
    /// Set once the page was told that its window closes, so `App::closing` runs once.
    closed: Cell<bool>,
    /// Set once the window has closed.
    gone: Cell<bool>,
    /// The name of the window, from when it has a page.
    id: Cell<Option<WindowId>>,
    /// Whether Shift is held in the key press that the text system is given now.
    shift: Cell<bool>,
    /// Whether the input system knows that a password is written, which takes only Roman input sources.
    hides: Cell<bool>,
    /// What the system is told about the access tree.
    pub(crate) access: RefCell<Bridge>,
    /// The file paths of the drag over the window, read when it entered.
    files: RefCell<Rc<[PathBuf]>>,
    /// The press of the button that is down, from which the page can move the window.
    pressed: RefCell<Option<Retained<NSEvent>>>,
    /// Whether the pointer is over a window that covers this one, while a drag runs that can go on there.
    is_over_another: Cell<bool>,
    /// Whether the system drags files of the page.
    is_dragging_out: Cell<bool>,
    /// The number of the window that covers this one where the system drags files of the page.
    covered_by: Cell<Option<isize>>,
    /// The window and its menu bar, while it is open.
    kept: RefCell<Option<Kept>>,
    /// Where the system's window buttons go over the page.
    buttons: Cell<Option<CGPoint>>,
    /// The zoom of the page that they were put there for.
    buttons_zoom: Cell<Option<f32>>,
}

subclass! {
    /// The view that fills the window: it takes the events and draws. It is the
    /// delegate of the window too, and hears when the application ends.
    pub(crate) struct OrganzaView: NSView, state: ViewState,
        protocols: [
            "NSTextInputClient",
            "NSDraggingDestination",
            "NSDraggingSource",
            "NSWindowDelegate",
            "NSApplicationDelegate",
            "CAMetalDisplayLinkDelegate",
        ];
    /// What the tests ask the runtime about.
    const VIEW_METHODS;

    override "isFlipped" fn is_flipped(&self) -> bool {
        true
    }

    /// The view is a container for the page's nodes, not an element itself.
    override "isAccessibilityElement" fn is_accessibility_element(&self) -> bool {
        false
    }

    override "accessibilityChildren" fn accessibility_children(&self) -> Option<Retained<NSArray>> {
        self.access_children()
    }

    override "accessibilityHitTest:" fn accessibility_hit_test(&self, point: CGPoint) -> Option<Retained<Object>> {
        Some(self.access_hit_test(point))
    }

    override "accessibilityFocusedUIElement" fn accessibility_focused_element(&self) -> Option<Retained<Object>> {
        Some(self.access_focused())
    }

    override "acceptsFirstResponder" fn accepts_first_responder(&self) -> bool {
        true
    }

    override "acceptsFirstMouse:" fn accepts_first_mouse(&self, _event: Option<&NSEvent>) -> bool {
        true
    }

    /// The page says what moves the window. The system's own title bar, when it is not drawn, does not take the
    /// presses on the page under it.
    override "mouseDownCanMoveWindow" fn mouse_down_can_move_window(&self) -> bool {
        false
    }

    own "step:" fn step(&self, _link: &CADisplayLink) {
        // A call that was on its way when Metal's link took over.
        if self.read_state(|st| st.steady_link.is_some()) == Some(false) {
            self.frame();
        }
    }

    override "metalDisplayLink:needsUpdate:" fn metal_step(
        &self,
        _link: &CAMetalDisplayLink,
        update: &CAMetalDisplayLinkUpdate,
    ) {
        if let Ok(mut guard) = self.state().state.try_borrow_mut()
            && let Some(st) = guard.as_mut()
            && st.steady_link.is_some()
        {
            st.given = Some(update.drawable());
        } else {
            return;
        }
        self.frame();
        if let Ok(mut guard) = self.state().state.try_borrow_mut()
            && let Some(st) = guard.as_mut()
        {
            // A frame that had nothing to draw leaves it.
            st.given = None;
        }
    }

    /// The system's display options changed: reduced motion may have changed with them.
    own "displayOptionsChanged:" fn display_options_changed(&self, _notification: &NSNotification) {
        self.with_state(|st| st.ui.set_reduced_motion(system_reduces_motion()));
    }

    own "wake:" fn wake(&self, _timer: &NSTimer) {
        let Ok(mut guard) = self.state().state.try_borrow_mut() else { return };
        let Some(st) = guard.as_mut() else { return };
        st.timer = None;
        if st.visible {
            return st.set_paused(false);
        }
        drop(guard);
        // The system does not call the link of a window that is on no display.
        self.frame();
    }

    own "trimMemory:" fn trim_memory(&self, _timer: &NSTimer) {
        let Ok(mut guard) = self.state().state.try_borrow_mut() else { return };
        let Some(st) = guard.as_mut() else { return };
        st.trim = None;
        self.trim(st);
    }

    override "mouseMoved:" fn mouse_moved(&self, event: &NSEvent) {
        let pos = self.position(event);
        self.dispatch(event, Event::MouseMove { pos });
    }

    override "mouseDragged:" fn mouse_dragged(&self, event: &NSEvent) {
        if self.is_over_another(event) {
            return self.dispatch(event, Event::MouseExit);
        }
        let pos = self.position(event);
        self.dispatch(event, Event::MouseMove { pos });
    }

    override "mouseExited:" fn mouse_exited(&self, event: &NSEvent) {
        self.dispatch(event, Event::MouseExit);
    }

    override "mouseDown:" fn mouse_down(&self, event: &NSEvent) {
        // The left button with Control held is the right one, as in every Mac app.
        let control = keys::held(event.modifiers()).control;
        self.state().pressed.replace((!control).then(|| Retained::from(event)));
        self.button_down(event, if control { PointerButton::Secondary } else { PointerButton::Primary });
    }

    override "rightMouseDown:" fn right_mouse_down(&self, event: &NSEvent) {
        // An event that another program made may have the number of the left button.
        self.button_down(event, PointerButton::Secondary);
    }

    override "otherMouseDown:" fn other_mouse_down(&self, event: &NSEvent) {
        if let Some(button) = keys::extra_button(event.button()) {
            self.button_down(event, button);
        }
    }

    override "mouseUp:" fn mouse_up(&self, event: &NSEvent) {
        let pos = self.position(event);
        self.dispatch(event, Event::MouseUp { pos });
        self.state().pressed.take();
        self.state().is_over_another.set(false);
    }

    override "scrollWheel:" fn scroll_wheel(&self, event: &NSEvent) {
        let pos = self.position(event);
        let (dx, dy) = (event.scroll_x(), event.scroll_y());
        let factor = if event.has_precise_scroll() { 1. } else { 20. };
        let delta = self.on_page(Point { x: -(dx * factor) as f32, y: -(dy * factor) as f32 });
        self.dispatch(event, Event::Scroll { pos, delta });
    }

    override "flagsChanged:" fn flags_changed(&self, event: &NSEvent) {
        let held = keys::held(event.modifiers());
        self.act(|ui| ui.set_modifiers(held));
    }

    override "keyDown:" fn key_down(&self, event: &NSEvent) {
        self.route_key(event, &event_key(event));
    }

    /// Asked before the main menu. A key that is the shortcut of an app
    /// item, enabled or not, takes the keyDown path and is not left to the
    /// menu, so an item runs by its shortcut only through this view. The key
    /// of an item of the bar's own, such as Command-W, is left to it when
    /// neither the page nor the app uses it. No keyDown follows then: the bar
    /// takes the key of an item that is off too.
    override "performKeyEquivalent:" fn perform_key_equivalent(&self, event: &NSEvent) -> bool {
        if let Some(command) = self.shortcut_command(event) {
            self.edit(command);
            return true;
        }
        let key = event_key(event);
        if self.has_app_shortcut(&key) {
            self.route_key(event, &key);
            return true;
        }
        menu::is_own_key(&key) && self.press_key(&key)
    }

    own "cut:" fn cut(&self, _sender: Option<&Object>) {
        self.edit(EditCommand::Cut);
    }

    own "copy:" fn copy(&self, _sender: Option<&Object>) {
        self.edit(EditCommand::Copy);
    }

    own "paste:" fn paste(&self, _sender: Option<&Object>) {
        self.edit(EditCommand::Paste);
    }

    own "selectAll:" fn select_all(&self, _sender: Option<&Object>) {
        self.edit(EditCommand::SelectAll);
    }

    own "undo:" fn undo(&self, _sender: Option<&Object>) {
        self.edit(EditCommand::Undo);
    }

    own "redo:" fn redo(&self, _sender: Option<&Object>) {
        self.edit(EditCommand::Redo);
    }

    /// The Edit items are enabled only while a text input has focus, and
    /// Undo and Redo only when the focused input can undo or redo. Copy
    /// and Select All are also enabled while text of the page is selected.
    override "validateMenuItem:" fn validate_menu_item(&self, item: &NSMenuItem) -> bool {
        let action = item.action().and_then(|sel| sel.name().to_str().ok()).unwrap_or_default();
        if action == "organzaMenuItem:" {
            let (enabled, checked) = self.app_item_state(item.tag());
            item.set_state(checked.into());
            return enabled;
        }
        let page_edit = match action {
            "copy:" => self.takes_edit(&EditCommand::Copy),
            "selectAll:" => self.takes_edit(&EditCommand::SelectAll),
            _ => false,
        };
        if page_edit {
            return true;
        }
        let (can_undo, can_redo) = self.undo_redo_state();
        menu::item_enabled(action, self.is_editing(), can_undo, can_redo)
    }

    /// Runs the app's menu item that the menu bar chose, by its tag.
    own "organzaMenuItem:" fn organza_menu_item(&self, item: &NSMenuItem) {
        self.run_app_item(item.tag());
    }

    override "setFrameSize:" fn set_frame_size(&self, size: CGSize) {
        self.set_frame_size_of_view(size);
        self.resized();
    }

    override "viewDidChangeBackingProperties" fn backing_changed(&self) {
        self.resized();
    }


    override "insertText:replacementRange:" fn insert_text_replacement_range(&self, string: &Object, replacement: NSRange) {
        let text = plain_text(string);
        self.act(|ui| {
            select_replacement(ui, replacement);
            ui.edit(EditCommand::Insert(text));
        });
    }

    override "doCommandBySelector:" fn do_command_by_selector(&self, selector: Sel) {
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
            let line_break = command == EditCommand::Enter && self.state().shift.get();
            self.edit(if line_break { EditCommand::LineBreak } else { command });
        }
    }

    override "setMarkedText:selectedRange:replacementRange:" fn set_marked_text(&self, string: &Object, selected: NSRange, replacement: NSRange) {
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

    override "unmarkText" fn unmark_text(&self) {
        self.edit(EditCommand::Unmark);
    }

    override "selectedRange" fn selected_range(&self) -> NSRange {
        self.focused_input().map_or_else(no_range, |f| utf16_range(&f.text, f.selection))
    }

    override "markedRange" fn marked_range(&self) -> NSRange {
        self.focused_input().and_then(|f| f.marked.map(|m| utf16_range(&f.text, m))).unwrap_or_else(no_range)
    }

    override "hasMarkedText" fn has_marked_text(&self) -> bool {
        self.focused_input().is_some_and(|f| f.marked.is_some())
    }

    /// Nil: the input has no attributed text to give.
    override "attributedSubstringForProposedRange:actualRange:" fn attributed_substring(&self, _range: NSRange, _actual: *mut NSRange) -> Option<Retained<NSAttributedString>> {
        None
    }

    /// None.
    override "validAttributesForMarkedText" fn valid_attributes(&self) -> Option<Retained<NSArray>> {
        Some(NSArray::new())
    }

    override "firstRectForCharacterRange:actualRange:" fn first_rect(&self, range: NSRange, actual: *mut NSRange) -> CGRect {
        if !actual.is_null() {
            // SAFETY: the system gives nil or a place for a range.
            unsafe { *actual = range };
        }
        self.caret_on_screen()
    }

    override "characterIndexForPoint:" fn character_index(&self, _point: CGPoint) -> usize {
        NOT_FOUND
    }

    // Finder file drags. The copy badge shows only over a node that takes
    // the files; a drop hands their paths to the page in the order given.

    override "draggingEntered:" fn dragging_entered(&self, sender: &NSDraggingInfo) -> NSDragOperation {
        // The page knows its own files.
        let files = if self.state().is_dragging_out.get() { Vec::new() } else { files_on(&sender.pasteboard()) };
        self.state().files.replace(files.into());
        self.files_at(sender)
    }

    override "draggingUpdated:" fn dragging_updated(&self, sender: &NSDraggingInfo) -> NSDragOperation {
        self.files_at(sender)
    }

    override "draggingExited:" fn dragging_exited(&self, _sender: Option<&NSDraggingInfo>) {
        self.state().files.take();
        self.act(|ui| ui.files_exit());
    }

    override "performDragOperation:" fn perform_drag_operation(&self, sender: &NSDraggingInfo) -> bool {
        let pos = self.drag_position(sender);
        let files = self.state().files.take();
        let mut took = false;
        self.act(|ui| took = ui.files_drop(pos, files.to_vec()));
        took
    }

    override "draggingSession:sourceOperationMaskForDraggingContext:" fn drag_offers(
        &self,
        _session: &NSDraggingSession,
        context: NSDraggingContext,
    ) -> NSDragOperation {
        files_out::offered(context == NSDraggingContext::WithinApplication)
    }

    override "draggingSession:movedToPoint:" fn drag_moved(&self, _session: &NSDraggingSession, at: CGPoint) {
        self.give_way(at);
    }

    override "draggingSession:endedAtPoint:operation:" fn drag_ended(
        &self,
        _session: &NSDraggingSession,
        _at: CGPoint,
        _done: NSDragOperation,
    ) {
        self.end_drag_out();
    }

    /// The window was covered, minimized or hidden, or it can be seen again.
    override "windowDidChangeOcclusionState:" fn window_did_change_occlusion(&self, _notification: &NSNotification) {
        let visible = self.window().is_none_or(|w| w.occlusion_state().contains(NSWindowOcclusionState::Visible));
        self.set_visible(visible);
    }

    /// The system laid out its title bar, with the buttons at their usual place.
    override "windowDidResize:" fn window_did_resize(&self, _notification: &NSNotification) {
        self.place_window_buttons();
    }

    override "windowDidExitFullScreen:" fn window_did_exit_full_screen(&self, _notification: &NSNotification) {
        self.place_window_buttons();
    }

    /// The keyboard went to another window, and the release of the modifier keys with it.
    override "windowDidResignKey:" fn window_did_resign_key(&self, _notification: &NSNotification) {
        self.act(|ui| ui.set_modifiers(KeyModifiers::default()));
        self.show_bar(false);
    }

    override "windowDidBecomeKey:" fn window_did_become_key(&self, _notification: &NSNotification) {
        self.show_bar(true);
    }

    /// The Quit item of a window in another program: the program decides.
    own "organzaQuit:" fn organza_quit(&self, _sender: Option<&Object>) {
        program::ask_to_quit();
    }

    /// The close button and Close in the menu ask first.
    override "windowShouldClose:" fn window_should_close(&self, _window: &NSWindow) -> bool {
        self.may_close()
    }

    override "windowWillClose:" fn window_will_close(&self, _notification: &NSNotification) {
        self.run_closing();
        self.state().gone.set(true);
        if let Some(id) = self.id() {
            queue::close(id);
        }
        // AppKit still uses the window and the view until this event is over. The windows that the page asked for in
        // `App::closing` are open by then.
        on_main_queue(program::end_closed);
    }

    /// Quit ends the app through here, so `App::closing` runs on Quit too.
    override "applicationWillTerminate:" fn application_will_terminate(&self, _notification: &NSNotification) {
        self.run_closing();
    }
}

messages! {
    /// What the tests ask the runtime about.
    const VIEW_SENT;

    impl OrganzaView {
        /// A view of `frame` in its window.
        super_init with_frame(frame: CGRect) -> Retained<OrganzaView> = "initWithFrame:";
        /// What a view does when its size changes.
        super_call set_frame_size_of_view(size: CGSize) = "setFrameSize:";
    }
}

#[cfg(test)]
impl OrganzaView {
    /// Gives the view its state, for the tests that ask it questions.
    pub(crate) fn install(&self, state: State) {
        self.state().state.replace(Some(state));
    }

    /// Holds the state borrowed, as a request during a frame finds it.
    pub(crate) fn hold_state(&self) -> std::cell::RefMut<'_, Option<State>> {
        self.state().state.borrow_mut()
    }
}

/// The key of a key press event, as [`Key`] names it.
fn event_key(event: &NSEvent) -> Key {
    let chars = event.characters_ignoring_modifiers().map(|c| c.to_string());
    let key = keys::organza_key(chars.as_deref().unwrap_or(""), event.key_code(), event.modifiers());
    let is_insert =
        event.key_code() == keys::HELP && event.cg_event().is_some_and(|event| keys::has_insert(event.keyboard_type()));
    if is_insert { Key { name: "insert".into(), ..key } } else { key }
}

/// Whether the system asks for less motion: the Reduce Motion setting.
fn system_reduces_motion() -> bool {
    NSWorkspace::shared().reduces_motion()
}

/// The system's cursor for an Organza cursor. `newer` says that the system has the shapes of macOS 15.
fn system_cursor(cursor: Cursor, newer: bool) -> Retained<NSCursor> {
    // Of `frameResizeCursorFromPosition:inDirections:`: a corner is the sum of its two edges.
    const TOP_LEFT: usize = 1 | 1 << 1;
    const TOP_RIGHT: usize = 1 | 1 << 3;
    const BOTH_WAYS: usize = 1 | 1 << 1;
    match cursor {
        Cursor::Default | Cursor::Help | Cursor::Progress | Cursor::Wait => NSCursor::arrow(),
        Cursor::Pointer => NSCursor::pointing_hand(),
        Cursor::Text => NSCursor::i_beam(),
        Cursor::VerticalText => NSCursor::vertical_i_beam(),
        Cursor::Crosshair => NSCursor::crosshair(),
        Cursor::Grab | Cursor::Move => NSCursor::open_hand(),
        Cursor::Grabbing => NSCursor::closed_hand(),
        Cursor::NotAllowed => NSCursor::not_allowed(),
        Cursor::ResizeX | Cursor::ResizeColumn if newer => NSCursor::column_resize(),
        Cursor::ResizeY | Cursor::ResizeRow if newer => NSCursor::row_resize(),
        Cursor::ResizeX | Cursor::ResizeColumn => NSCursor::resize_left_right(),
        Cursor::ResizeY | Cursor::ResizeRow => NSCursor::resize_up_down(),
        Cursor::ResizeUp => NSCursor::resize_up(),
        Cursor::ResizeDown => NSCursor::resize_down(),
        Cursor::ResizeLeft => NSCursor::resize_left(),
        Cursor::ResizeRight => NSCursor::resize_right(),
        Cursor::ResizeNwse if newer => NSCursor::frame_resize(TOP_LEFT, BOTH_WAYS),
        Cursor::ResizeNesw if newer => NSCursor::frame_resize(TOP_RIGHT, BOTH_WAYS),
        Cursor::ZoomIn if newer => NSCursor::zoom_in(),
        Cursor::ZoomOut if newer => NSCursor::zoom_out(),
        Cursor::ResizeNwse | Cursor::ResizeNesw | Cursor::ZoomIn | Cursor::ZoomOut => NSCursor::arrow(),
        Cursor::ContextMenu => NSCursor::context_menu(),
        Cursor::Alias => NSCursor::drag_link(),
        Cursor::Copy => NSCursor::drag_copy(),
        // A picture with nothing on it. `[NSCursor hide]` would hide the pointer in every window until it is undone.
        Cursor::Hidden => {
            NSCursor::with_image(&NSImage::with_size(CGSize { width: 16., height: 16. }), CGPoint { x: 0., y: 0. })
        }
    }
}

/// Shows the system's cursor for an Organza cursor.
fn show_cursor(cursor: Cursor) {
    system_cursor(cursor, NSCursor::has_newer_shapes()).set();
}

impl OrganzaView {
    /// A view of `frame` with no state yet. It takes file drags from the Finder.
    pub(crate) fn new(_mtm: MainThreadMarker, frame: CGRect) -> Retained<Self> {
        let view = OrganzaView::with_frame(ViewState::default(), frame);
        // SAFETY: the array holds one string.
        unsafe { view.register_for_drags(&NSArray::from_slice(&[appkit::pasteboard_file_url()])) };
        view
    }

    /// The copy badge for the files over the window at the drag's place:
    /// copy when a node takes them, none otherwise. The paths were read when
    /// the drag entered.
    fn files_at(&self, sender: &NSDraggingInfo) -> NSDragOperation {
        let pos = self.drag_position(sender);
        let files = self.state().files.borrow().clone();
        let is_own = self.state().is_dragging_out.get();
        let mut accepted = false;
        self.act(|ui| {
            if is_own {
                // No event says so while the system has the pointer.
                ui.set_modifiers(keys::held(NSEvent::modifiers_now()));
            }
            accepted = ui.files_over(pos, &files);
        });
        match accepted {
            true if is_own => files_out::own_drop(sender.offered()),
            true => NSDragOperation::Copy,
            false => NSDragOperation::None,
        }
    }

    /// Whether the pointer is over another window that covers this one, while something is dragged that can go on
    /// there. The system tells this one of the pointer for as long as the button is down.
    fn is_over_another(&self, event: &NSEvent) -> bool {
        let state = self.state();
        let can_go_out = state.is_over_another.get() || self.read_ui(Ui::can_drag_out) == Some(true);
        let (true, Some(mtm), Some(window)) = (can_go_out, MainThreadMarker::new(), self.window()) else {
            return false;
        };
        let at = event.location();
        let place = self.point_from(at, None);
        let size = self.bounds().size;
        let is_in_page = (0. ..size.width).contains(&place.x) && (0. ..size.height).contains(&place.y);
        let is_over = is_in_page && NSWindow::number_at(mtm, window.point_to_screen(at), 0) != window.number();
        state.is_over_another.set(is_over);
        is_over
    }

    /// Has the system drag the files that the page wants dragged out of the window, if it does. The system calls the
    /// view back from here, so no borrow of the state may be held.
    fn drag_files_out(&self) {
        let mut files = None;
        self.with_state(|st| files = st.ui.take_files_out());
        let Some(files) = files else { return };
        let press = self.state().pressed.take();
        self.state().is_dragging_out.set(true);
        if !press.is_some_and(|press| files_out::drag(self, &press, &files)) {
            self.end_drag_out();
        }
    }

    /// The files are dragged at `at` of the screen. While that is on a window that covers this one, this one takes
    /// nothing of the pointer: the system brings it to the front as the button goes up, and would give it the files.
    fn give_way(&self, at: CGPoint) {
        let (Some(mtm), Some(window)) = (MainThreadMarker::new(), self.window()) else { return };
        let before = self.state().covered_by.get();
        let top = NSWindow::number_at(mtm, at, 0);
        let is_covered = || {
            let (place, size) = (self.point_from(window.point_from_screen(at), None), self.bounds().size);
            let is_in_page = (0. ..size.width).contains(&place.x) && (0. ..size.height).contains(&place.y);
            is_in_page && top != window.number()
        };
        // A window that gives way is not found, so only the one that covered it says that it still does.
        let is_covered = before.map_or_else(is_covered, |before| before == top);
        self.cover(is_covered.then_some(top));
    }

    fn cover(&self, by: Option<isize>) {
        if self.state().covered_by.replace(by).is_some() != by.is_some()
            && let Some(window) = self.window()
        {
            window.set_gives_way(by.is_some());
        }
    }

    /// The drag of files out of the window is over, and the system had the release of the button.
    fn end_drag_out(&self) {
        self.cover(None);
        self.state().is_dragging_out.set(false);
        self.state().is_over_another.set(false);
        self.act(|ui| {
            ui.set_modifiers(keys::held(NSEvent::modifiers_now()));
            ui.files_out_ended();
        });
    }

    /// Where a drag is on the page.
    fn drag_position(&self, sender: &NSDraggingInfo) -> Point {
        let p = self.point_from(sender.location(), None);
        self.on_page(Point { x: p.x as f32, y: p.y as f32 })
    }

    /// The place on the page of a point of the view, which the page may be zoomed in.
    pub(crate) fn on_page(&self, p: Point) -> Point {
        self.read_ui(|ui| ui.window_to_page(p)).unwrap_or(p)
    }

    /// Gives the view its state, starts its display link paused until a frame
    /// is wanted, and gives it what is queued for its window.
    /// `max_fps` caps the link's rate below the display's.
    pub(crate) fn start(view: &Retained<Self>, state: State, max_fps: Option<f32>) {
        let id = state.ui.window_id();
        view.state().id.set(Some(id));
        view.state().state.replace(Some(state));
        if let Some(st) = view.state().state.borrow_mut().as_mut() {
            st.ui.set_reduced_motion(system_reduces_motion());
        }
        let center = NSWorkspace::shared().notification_center();
        // SAFETY: the view outlives the window, and the selector is the one `displayOptionsChanged:` defines.
        unsafe {
            center.add_observer(
                view.as_object(),
                selector!("displayOptionsChanged:"),
                Some(appkit::display_options_changed()),
                None,
            )
        };
        // SAFETY: the view defines `step:`, which takes the link.
        let link = unsafe { view.display_link(view.as_object(), selector!("step:")) };
        if let Some(fps) = max_fps {
            link.set_preferred_rate(one_rate(fps));
        }
        link.add_to(&NSRunLoop::main(), run_loop_common_modes());
        if let Some(st) = view.state().state.borrow_mut().as_mut() {
            (st.link, st.max_fps) = (Some(link), max_fps);
        }
        program::join(view, id);
    }

    /// Has the system's window buttons over the page, the first one at `at`.
    pub(crate) fn keep_window_buttons(&self, at: CGPoint) {
        self.state().buttons.set(Some(at));
    }

    /// Puts the system's window buttons where the app wants them, and tells the page.
    pub(crate) fn place_window_buttons(&self) {
        let (Some(at), Some(window)) = (self.state().buttons.get(), self.window()) else { return };
        let zoom = self.read_state(|st| st.ui.zoom()).or(self.state().buttons_zoom.get());
        self.state().buttons_zoom.set(zoom);
        let place = window_buttons::place(&window, at, zoom.unwrap_or(1.).into());
        self.with_state(|st| st.ui.set_window_buttons(place));
    }

    /// Moves the system's window buttons with a page that has another zoom now.
    fn zoom_window_buttons(&self) {
        let zoom = self.read_state(|st| st.ui.zoom());
        if self.state().buttons.get().is_some() && zoom.is_some() && zoom != self.state().buttons_zoom.get() {
            self.place_window_buttons();
        }
    }

    /// Has the view hold its window, and hear when the application ends.
    pub(crate) fn keep(&self, kept: Kept) {
        self.state().kept.replace(Some(kept));
        // SAFETY: the method takes the notification. The view stops listening in `leave`.
        unsafe {
            NSNotificationCenter::shared().add_observer(
                self.as_object(),
                selector!("applicationWillTerminate:"),
                Some(appkit::application_will_terminate()),
                None,
            )
        };
    }

    /// The name of the window, from when it has a page.
    pub(crate) fn id(&self) -> Option<WindowId> {
        self.state().id.get()
    }

    /// Whether the window is open, and its page was not told that it closes.
    pub(crate) fn is_open(&self) -> bool {
        !self.state().closed.get() && !self.is_gone()
    }

    /// Whether the window has closed.
    pub(crate) fn is_gone(&self) -> bool {
        self.state().gone.get()
    }

    /// Whether an event or a frame has the page now.
    pub(crate) fn is_busy(&self) -> bool {
        self.state().state.try_borrow_mut().is_err()
    }

    /// Whether Metal's own display link paces the frames of the window now.
    pub(crate) fn is_steady(&self) -> bool {
        self.read_state(|st| st.steady_link.is_some()).unwrap_or(false)
    }

    fn show_bar(&self, show: bool) {
        let Some(mtm) = MainThreadMarker::new() else { return };
        if let Ok(mut kept) = self.state().kept.try_borrow_mut()
            && let Some(kept) = kept.as_mut()
        {
            kept.show_bar(&NSApplication::shared(mtm), show);
        }
    }

    /// Ends all that keeps the view alive or calls it, and drops the page.
    pub(crate) fn leave(&self) {
        self.show_bar(false);
        NSWorkspace::shared().notification_center().remove_observer(self.as_object());
        NSNotificationCenter::shared().remove_observer(self.as_object());
        let mut state = self.state().state.take();
        if let Some(st) = &mut state {
            st.end_steady();
            if let Some(link) = &st.link {
                link.invalidate();
            }
            for timer in st.timer.iter().map(|(_, timer)| timer).chain(&st.trim) {
                timer.invalidate();
            }
        }
        self.state().access.take();
        if let Some(id) = self.id() {
            file_dialog::forget(id);
        }
        if let Some(kept) = self.state().kept.take() {
            kept.let_go();
        }
        drop(state);
        return_free_pages();
    }

    /// Where the pointer is on the page.
    fn position(&self, event: &NSEvent) -> Point {
        let p = self.point_from(event.location(), None);
        self.on_page(Point { x: p.x as f32, y: p.y as f32 })
    }

    fn with_state(&self, f: impl FnOnce(&mut State)) {
        let Ok(mut guard) = self.state().state.try_borrow_mut() else { return };
        let Some(st) = guard.as_mut() else { return };
        f(st);
        if st.visible && st.ui.wants_frame() {
            st.set_paused(false);
        } else {
            self.plan_wake(st);
        }
        if !st.visible {
            // No frame comes to clean up after what changed.
            self.trim_in(st, REST);
        }
    }

    /// Asks the app whether the window may close. One whose page is in use has no say.
    pub(crate) fn may_close(&self) -> bool {
        if !self.is_open() {
            return true;
        }
        let mut may = true;
        self.settled(self.update(|st| may = st.app.may_close(&mut st.ui)));
        may
    }

    /// Runs `App::closing` once. Later calls to [`crate::on_main`] are dropped. The
    /// flag is set only when `closing` ran, so a call skipped because the
    /// state was borrowed can still run.
    pub(crate) fn run_closing(&self) {
        if self.state().closed.get() {
            return;
        }
        let mut ran = false;
        self.with_state(|st| {
            st.app.closing(&mut st.ui);
            ran = true;
        });
        if ran {
            self.state().closed.set(true);
            self.pass_on();
        }
    }

    /// Gives the press of a mouse button to the page.
    fn button_down(&self, event: &NSEvent, button: PointerButton) {
        self.dispatch(event, Event::ButtonDown { pos: self.position(event), button });
    }

    /// Gives `event` to the page, with the modifiers held in the system's event `from`.
    fn dispatch(&self, from: &NSEvent, event: Event) {
        let held = keys::held(from.modifiers());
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
        if cursor != self.state().cursor.get() {
            self.state().cursor.set(cursor);
            show_cursor(cursor);
        }
    }

    /// [`Self::update`] on the Ui, and then the end of a composition that lost its input.
    pub(crate) fn act(&self, f: impl FnOnce(&mut Ui)) {
        self.settled(self.update(|st| f(&mut st.ui)));
    }

    /// Ends the composition of an input that lost the focus (`lost_input`), syncs the access
    /// tree, and does what the page asked of the window and the system.
    fn settled(&self, lost_input: bool) {
        if lost_input {
            self.discard_composition();
        }
        self.follow_password();
        self.sync_access();
        self.obey();
        self.show_file_dialog();
        self.show_notifications();
        self.pass_on();
    }

    /// Passes on what the page asked about other windows.
    fn pass_on(&self) {
        let (mut windows, mut tasks) = (Vec::new(), Vec::new());
        self.with_state(|st| (windows, tasks) = (st.ui.take_new_windows(), st.ui.take_window_tasks()));
        program::ask(windows, tasks);
    }

    /// Does what the page asked of its window. The system calls the view back from here, so no borrow of the state
    /// may be held.
    fn obey(&self) {
        let Some(window) = self.window() else { return };
        let mut commands = Vec::new();
        self.with_state(|st| commands = st.ui.take_window_commands());
        for command in commands {
            match command {
                WindowCommand::Minimize => window.miniaturize(None),
                WindowCommand::ToggleMaximize if window.style().contains(NSWindowStyleMask::FullScreen) => {
                    window.toggle_full_screen(None);
                }
                WindowCommand::ToggleMaximize => window.zoom(None),
                WindowCommand::Close if self.may_close() => window.close(),
                WindowCommand::Close => {}
                WindowCommand::ToFront => crate::mac::to_front(&window),
                WindowCommand::Move => {
                    // The system keeps the release of the button for itself.
                    if let Some(press) = self.state().pressed.take() {
                        window.drag_with(&press);
                    }
                }
            }
        }
        self.drag_files_out();
    }

    /// Shows the next dialog that the page asked for. The system draws the window while it
    /// opens a panel, so no borrow of the state may be held.
    fn show_file_dialog(&self) {
        let (Some(mtm), Some(window)) = (MainThreadMarker::new(), self.window()) else { return };
        let mut next = None;
        self.with_state(|st| next = st.ui.take_file_dialog());
        if let (Some((id, dialog)), Some(of)) = (next, self.id()) {
            file_dialog::show(mtm, &window, of, id, &dialog);
        }
    }

    /// Hands the notifications of the page to the system.
    fn show_notifications(&self) {
        let Some(of) = self.id() else { return };
        let mut asked = Vec::new();
        self.with_state(|st| asked.extend(iter::from_fn(|| st.ui.take_notification())));
        for (id, notification) in asked {
            notifications::show(of, id, notification);
        }
    }

    /// Sends a key press the way the text system, the Ui and the app are
    /// ordered for it: typed into a focused input, or else given to the Ui
    /// and then the app and the menus.
    fn route_key(&self, event: &NSEvent, key: &Key) {
        let mut used = false;
        self.act(|ui| used = ui.key_first(key));
        if used {
            return;
        }
        match self.route(key) {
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

    /// Where a key goes first, by what the focused input holds.
    fn route(&self, key: &Key) -> Route {
        keys::route(self.is_editing(), self.is_composing(), key)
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
        self.state().shift.set(event.modifiers().contains(NSEventModifierFlags::Shift));
        // SAFETY: the array holds one event.
        unsafe { self.interpret_key_events(&NSArray::from_slice(&[event])) };
        self.state().shift.set(false);
    }

    fn edit(&self, command: EditCommand) {
        self.act(|ui| {
            ui.edit(command);
        });
    }

    /// Tells the input system to drop its composition. AppKit calls back into
    /// the view from here, so no borrow of the state may be held.
    fn discard_composition(&self) {
        if let Some(context) = self.input_context() {
            context.discard_marked_text();
        }
    }

    /// Lets only Roman input sources type a password, as the others show what they compose in a window of their own.
    /// AppKit calls back into the view from here, so no borrow of the state may be held.
    fn follow_password(&self) {
        let is_password = |ui: &Ui| ui.focused_input().is_some_and(|id| ui.is_password(id));
        let Some(hides) = self.read_ui(is_password).filter(|&hides| hides != self.state().hides.get()) else { return };
        let Some(context) = self.input_context() else { return };
        self.state().hides.set(hides);
        let roman = hides.then(|| NSArray::from_slice(&[appkit::roman_input_sources()]));
        // SAFETY: the array holds one string.
        unsafe { context.allow_sources(roman.as_deref()) };
    }

    /// Reads the Ui, if the state is free.
    pub(crate) fn read_ui<R>(&self, f: impl FnOnce(&Ui) -> R) -> Option<R> {
        self.read_state(|st| f(&st.ui))
    }

    /// Reads the state, if it is free.
    fn read_state<R>(&self, f: impl FnOnce(&State) -> R) -> Option<R> {
        let guard = self.state().state.try_borrow().ok()?;
        guard.as_ref().map(f)
    }

    /// Whether the app's menu item with `tag` is enabled now, with all that hold it, and whether it has a check mark.
    fn app_item_state(&self, tag: isize) -> (bool, bool) {
        self.read_state(|st| {
            let path = menu::app_item(&st.menus, tag).unwrap_or_default();
            let enabled = !path.is_empty() && path.iter().all(|item| item.is_enabled(&st.ui));
            (enabled, path.last().and_then(|item| item.is_checked(&st.ui)) == Some(true))
        })
        .unwrap_or_default()
    }

    /// Runs the app's menu item with `tag` once with the Ui, and draws the change.
    fn run_app_item(&self, tag: isize) {
        self.settled(self.update(|st| {
            if let Some(item) = menu::app_item(&st.menus, tag).and_then(|path| path.last().copied()) {
                item.run(&mut st.ui);
            }
        }));
    }

    /// The edit that a Command shortcut makes in the focused input, or in the
    /// text selected on the page, if the event is one. Shortcuts with Control or Option are not edits.
    fn shortcut_command(&self, event: &NSEvent) -> Option<EditCommand> {
        let flags = event.modifiers();
        let command = flags.contains(NSEventModifierFlags::Command)
            && !flags.contains(NSEventModifierFlags::Control)
            && !flags.contains(NSEventModifierFlags::Option);
        if !command {
            return None;
        }
        let chars = event.characters_ignoring_modifiers()?;
        keys::shortcut_command(
            &keys::shortcut_key(chars.to_string(), event.key_code()),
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
                caret: ui.caret_rect(id).map(|caret| ui.page_to_window(caret)),
            })
        })
        .flatten()
    }

    /// The caret of the focused input, in screen coordinates, so the candidate window opens under it.
    fn caret_on_screen(&self) -> CGRect {
        let Some(caret) = self.focused_input().and_then(|f| f.caret) else { return CGRect::ZERO };
        let in_window = self.rect_to(ns_rect(caret), None);
        self.window().map_or(in_window, |window| window.rect_to_screen(in_window))
    }

    fn scale(&self) -> f64 {
        self.window().map_or(1., |w| w.scale())
    }

    fn resized(&self) {
        let bounds = self.bounds();
        let scale = self.scale();
        // A window that fills the screen has a button that gives it its size back, too.
        let is_large = |window: &NSWindow| window.style().contains(NSWindowStyleMask::FullScreen) || window.is_zoomed();
        let maximized = self.window().is_some_and(|window| is_large(&window));
        self.with_state(|st| {
            // The textures that Metal's link has ready have the old size.
            st.end_steady();
            st.layer.set_contents_scale(scale);
            // The targets of a hidden window are made again when it is shown.
            if !st.released {
                st.layer.set_drawable_size(pixel_size(bounds, scale));
            }
            st.size = Size { w: bounds.size.width as f32, h: bounds.size.height as f32 };
            st.scale = scale as f32;
            st.ui.set_window(st.size, st.scale);
            st.ui.set_window_maximized(maximized);
        });
    }

    fn frame(&self) {
        self.settled(self.draw_frame());
        self.zoom_window_buttons();
    }

    /// Runs one frame and draws it. Returns whether the focus left its input.
    fn draw_frame(&self) -> bool {
        let Ok(mut guard) = self.state().state.try_borrow_mut() else { return false };
        let Some(st) = guard.as_mut() else { return false };
        let before = st.ui.focused();
        self.tick(st);
        before.is_some() && st.ui.focused() != before
    }

    fn tick(&self, st: &mut State) {
        st.frames += 1;
        let info = FrameInfo { frame: st.frames, time: Instant::now() };
        st.ui.start_frame(info.time);
        st.app.frame(&mut st.ui, &info);
        // The zoom that the app asked for.
        st.ui.set_window(st.size, st.scale);
        let tick = st.ui.take_tick() && st.visible;
        if !st.ui.wants_frame() || !st.visible {
            if tick {
                return;
            }
            st.set_paused(true);
            self.plan_wake(st);
            if st.drawn.is_some() {
                self.trim_in(st, REST);
            }
            return;
        }
        if no_pixels(st.ui.viewport()) {
            return;
        }
        st.ui.prepare();
        let panels = zoomed_panels(&st.ui);
        if let Some(mtm) = MainThreadMarker::new() {
            let dark = st.ui.dark_glass().unwrap_or(st.dark_glass);
            st.panes.sync(mtm, self, &panels, dark);
        }
        st.layer.set_opaque(panels.is_empty());
        st.renderer.set_see_through(!panels.is_empty());
        if let Some(drawable) = st.given.take() {
            st.renderer.draw_into(&st.ui, || Some(drawable));
        } else {
            st.end_steady();
            st.renderer.draw(&st.ui, &st.layer);
        }
        if st.ui.wants_picture() {
            let size = pixel_size(self.bounds(), f64::from(st.scale));
            let size = (size.width as usize, size.height as usize);
            let pixels = st.renderer.capture(&st.ui, size.0, size.1);
            st.ui.answer_pictures(size, pixels);
        }
        st.count_frame(self);
        st.drawn = Some(Instant::now());
        self.refresh_cursor(&st.ui);
    }

    /// Sets the timer to the next time the page asked to be woken at.
    fn plan_wake(&self, st: &mut State) {
        let next = st.ui.next_wake();
        // One that fired while the state was in use, as under an open panel, did nothing.
        let planned = st.timer.as_ref().filter(|(_, timer)| timer.is_valid()).map(|(at, _)| *at);
        if next == planned {
            return;
        }
        if let Some((_, old)) = st.timer.take() {
            old.invalidate();
        }
        st.timer = next.map(|at| {
            let delay = at.saturating_duration_since(Instant::now()).as_secs_f64();
            // SAFETY: `wake:` is a method of this view that takes the timer.
            (at, unsafe { self.timer(delay, selector!("wake:")) })
        });
    }

    /// A timer that calls `selector` of this view once, `delay` seconds from now.
    ///
    /// # Safety
    ///
    /// `selector` names a method of this view that takes an `NSTimer`.
    unsafe fn timer(&self, delay: f64, selector: Sel) -> Retained<NSTimer> {
        // SAFETY: the view outlives its timers: the window keeps it until the process exits.
        let timer = unsafe { NSTimer::after(delay, self.as_object(), selector, None, false) };
        NSRunLoop::main().add_timer(&timer, run_loop_common_modes());
        timer
    }

    /// Looks `delay` from now whether there is memory to give back, unless a
    /// look is due already.
    fn trim_in(&self, st: &mut State, delay: Duration) {
        if st.trim.as_ref().is_none_or(|timer| !timer.is_valid()) {
            // SAFETY: `trimMemory:` is a method of this view that takes the timer.
            st.trim = Some(unsafe { self.timer(delay.as_secs_f64(), selector!("trimMemory:")) });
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
            st.layer.set_drawable_size(CGSize { width: 1., height: 1. });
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
                st.end_steady();
                // `with_state` plans the trim, counted from now.
                if let Some(timer) = st.trim.take() {
                    timer.invalidate();
                }
            } else if std::mem::take(&mut st.released) {
                st.layer.set_drawable_size(pixel_size(bounds, scale));
                st.ui.request_frame();
            }
        });
    }
}

/// The glass of the page where it is in the window.
fn zoomed_panels(ui: &Ui) -> Vec<GlassPanel> {
    let mut panels = ui.glass_panels();
    for panel in &mut panels {
        panel.rect = ui.page_to_window(panel.rect);
        let zoom = ui.zoom();
        let Corners { tl, tr, br, bl } = panel.radius;
        panel.radius = Corners { tl: tl * zoom, tr: tr * zoom, br: br * zoom, bl: bl * zoom };
    }
    panels
}

/// The size in device pixels of a view of `bounds` at `scale`.
fn pixel_size(bounds: CGRect, scale: f64) -> CGSize {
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

/// The range of rates that is one rate.
fn one_rate(fps: f32) -> CAFrameRateRange {
    CAFrameRateRange { minimum: fps, maximum: fps, preferred: fps }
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
fn plain_text(object: &Object) -> String {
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
    if range.location == NOT_FOUND {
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
pub(crate) fn no_range() -> NSRange {
    NSRange { location: NOT_FOUND, length: 0 }
}

/// The UTF-16 range of the bytes `bytes` in `text`.
pub(crate) fn utf16_range(text: &str, bytes: Range<usize>) -> NSRange {
    let start = keys::byte_to_utf16(text, bytes.start);
    NSRange { location: start, length: keys::byte_to_utf16(text, bytes.end) - start }
}

fn ns_rect(rect: Rect) -> CGRect {
    CGRect::new(rect.x as f64, rect.y as f64, rect.w as f64, rect.h as f64)
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use organza::text::FakeText;
    use organza::{div, size, text_input};

    use super::*;
    use crate::sys::appkit::NSEventType;
    use crate::sys::core_graphics::{CGEvent, KeyboardType};

    fn page() -> Ui {
        Ui::new(Box::new(FakeText::default()), size(800., 600.), 1., div().size_full())
    }

    /// The view of a window that is not on the screen, for its frames.
    fn view_of(ui: Ui) -> Retained<OrganzaView> {
        view_with(ui, Box::new(()))
    }

    /// The view of a window that is not on the screen, with its app.
    fn view_with(ui: Ui, app: Box<dyn App>) -> Retained<OrganzaView> {
        // SAFETY: the test makes a view only to run frames on it or to send it events, with no window and no event loop.
        let mtm = unsafe { MainThreadMarker::new_unchecked() };
        let view = OrganzaView::new(mtm, CGRect::new(0., 0., 800., 600.));
        let renderer = Renderer::new().expect("a Metal device");
        view.install(State::new(ui, app, renderer, CAMetalLayer::new(), Vec::new()));
        view
    }

    #[test]
    fn every_cursor_has_a_shape_on_this_macos_and_on_one_before_15() {
        // The arrow and the I-beam come with the application, which a test does not have.
        let comes_later =
            |cursor| matches!(cursor, Cursor::Default | Cursor::Help | Cursor::Progress | Cursor::Wait | Cursor::Text);
        let is_new =
            |cursor| matches!(cursor, Cursor::ResizeNwse | Cursor::ResizeNesw | Cursor::ZoomIn | Cursor::ZoomOut);
        for cursor in Cursor::ALL.into_iter().filter(|&cursor| !comes_later(cursor)) {
            // A name that the system does not know, or no answer, ends the test.
            if NSCursor::has_newer_shapes() {
                system_cursor(cursor, true);
            }
            if !is_new(cursor) {
                system_cursor(cursor, false);
            }
        }
        if !NSCursor::has_newer_shapes() {
            return;
        }
        let corners = [Cursor::ResizeNwse, Cursor::ResizeNesw].map(|cursor| system_cursor(cursor, true));
        assert!(!std::ptr::eq(&raw const *corners[0], &raw const *corners[1]));
    }

    /// The press of a letter with Command held.
    fn command_key(letter: &str, code: u16) -> Retained<NSEvent> {
        let (text, held) = (NSString::from_text(letter), NSEventModifierFlags::Command);
        NSEvent::key_event(NSEventType::KeyDown, CGPoint::default(), held, 0., 0, None, &text, &text, false, code)
            .expect("a key event")
    }

    fn planned(view: &OrganzaView) -> Option<Instant> {
        view.hold_state().as_ref()?.timer.as_ref().map(|(at, _)| *at)
    }

    #[test]
    fn a_new_view_takes_file_url_drags_from_the_finder() {
        // SAFETY: the test makes a view only to read its registration, with no window and no event loop.
        let mtm = unsafe { MainThreadMarker::new_unchecked() };
        let view = OrganzaView::new(mtm, CGRect::new(0., 0., 800., 600.));
        let types = view.drag_types();
        let file_url = appkit::pasteboard_file_url();
        assert!(
            types.iter().any(|t| t.downcast_ref::<NSString>() == Some(file_url)),
            "the view registers the file URL type"
        );
    }

    #[test]
    fn the_files_of_a_drag_are_read_in_order_and_other_text_is_not_a_file() {
        let pasteboard = crate::clipboard::a_pasteboard_of_its_own();
        assert!(files_on(&pasteboard).is_empty());
        pasteboard.clear();
        assert!(pasteboard.set_string(&NSString::from_text("file:///tmp/a%20b.txt"), appkit::pasteboard_file_url()));
        assert_eq!(files_on(&pasteboard), [PathBuf::from("/tmp/a b.txt")]);
        pasteboard.clear();
        assert!(pasteboard.set_string(&NSString::from_text("/tmp/a"), appkit::pasteboard_text()));
        assert!(files_on(&pasteboard).is_empty());
        pasteboard.release_globally();
    }

    /// An app that closes a tab with Command-W and keeps each key it is asked for.
    struct Tabs(Rc<RefCell<Vec<String>>>);

    impl App for Tabs {
        fn key(&mut self, _ui: &mut Ui, key: &Key) -> bool {
            self.0.borrow_mut().push(key.name.clone());
            key.name == "w"
        }
    }

    #[test]
    fn the_page_and_the_app_have_a_key_of_the_menu_bar_before_the_bar() {
        let mut ui = page();
        let node = ui.append(ui.root(), div().focusable().on_key(|_, _, key| key.name == "c")).unwrap();
        ui.focus(node);
        let asked = Rc::new(RefCell::new(Vec::new()));
        let view = view_with(ui, Box::new(Tabs(asked.clone())));
        assert!(view.perform_key_equivalent(&command_key("c", 8)), "the page has it");
        assert!(view.perform_key_equivalent(&command_key("w", 13)), "the app has it");
        assert!(!view.perform_key_equivalent(&command_key("m", 46)), "Minimize has it");
        assert_eq!(*asked.borrow(), ["w", "m"]);
        // The bar has no item with this one, so AppKit sends it as a key press.
        let other = command_key("t", 17);
        assert!(!view.perform_key_equivalent(&other));
        view.key_down(&other);
        assert_eq!(*asked.borrow(), ["w", "m", "t"], "each key once");
    }

    /// The press of the key with the code 114 on a keyboard of this type.
    fn help_key(keyboard: KeyboardType, held: NSEventModifierFlags) -> Retained<NSEvent> {
        NSEvent::from_cg_event(&CGEvent::key_press(keys::HELP, held, keyboard)).expect("a key event")
    }

    /// A keyboard for a PC with the layout of ISO, and one of Apple.
    const KEYBOARDS: [KeyboardType; 2] = [KeyboardType::ThirdPartyISOKbd, KeyboardType(34)];

    #[test]
    fn insert_of_a_keyboard_for_a_pc_has_its_name_and_help_of_apple_keeps_its_own() {
        use NSEventModifierFlags as Flags;
        for held in [Flags::EMPTY, Flags::Shift, Flags::Control, Flags::Command] {
            let names = KEYBOARDS.map(|keyboard| event_key(&help_key(keyboard, held)));
            assert_eq!(names.each_ref().map(|key| key.name.as_str()), ["insert", "\u{f746}"]);
            assert_eq!(names.map(|key| key.modifiers()), [keys::held(held); 2]);
        }
    }

    #[test]
    fn insert_in_a_focused_input_goes_to_the_app_and_neither_copies_nor_pastes() {
        let mut ui = page();
        let input = ui.append(ui.root(), text_input("abc").w(200.).h(40.)).unwrap();
        ui.focus(input);
        ui.edit(EditCommand::SelectAll);
        ui.copy_text("before");
        let asked = Rc::new(RefCell::new(Vec::new()));
        let view = view_with(ui, Box::new(Tabs(asked.clone())));
        for held in [NSEventModifierFlags::EMPTY, NSEventModifierFlags::Shift, NSEventModifierFlags::Control] {
            view.key_down(&help_key(KEYBOARDS[0], held));
        }
        assert_eq!(*asked.borrow(), ["insert"; 3]);
        let mut state = view.hold_state();
        let ui = &mut state.as_mut().unwrap().ui;
        assert_eq!((ui.copied_text().as_deref(), ui.input_text(input)), (Some("before"), Some("abc")));
    }

    #[test]
    fn insert_runs_the_menu_item_that_has_it_and_help_does_not() {
        let runs = Rc::new(Cell::new(0));
        let counter = runs.clone();
        let item = organza::MenuItem::new("Mark", move |_: &mut Ui| counter.set(counter.get() + 1));
        let menus = vec![Menu::new("Edit").item(item.shortcut("insert".parse().unwrap()))];
        let view = view_of(page());
        view.hold_state().as_mut().unwrap().menus = menus;
        let [insert, help] = KEYBOARDS.map(|keyboard| help_key(keyboard, NSEventModifierFlags::EMPTY));
        assert!(view.perform_key_equivalent(&insert), "before the bar is asked");
        assert_eq!(runs.get(), 1);
        view.key_down(&insert);
        assert_eq!(runs.get(), 2, "also when the system sends it as a key press alone");
        assert!(!view.perform_key_equivalent(&help));
        view.key_down(&help);
        assert_eq!(runs.get(), 2);
    }

    #[test]
    fn an_app_may_keep_its_window_open_until_it_was_told_that_it_closes() {
        struct Unsaved(Rc<Cell<bool>>);
        impl App for Unsaved {
            fn may_close(&mut self, _ui: &mut Ui) -> bool {
                !self.0.get()
            }
        }
        let unsaved = Rc::new(Cell::new(true));
        let view = view_with(page(), Box::new(Unsaved(unsaved.clone())));
        assert!(!view.may_close());
        unsaved.set(false);
        assert!(view.may_close());
        unsaved.set(true);
        view.run_closing();
        assert!(view.may_close());
    }

    /// The messages that the input system sends while a user types, with no window.
    #[test]
    fn the_input_system_types_and_composes_through_its_messages() {
        let root = div().child(text_input(""));
        let mut ui = Ui::new(Box::new(FakeText::default()), size(800., 600.), 1., root);
        ui.prepare();
        let input = ui.children(ui.root())[0];
        ui.focus(input);
        let view = view_of(ui);
        let typed = || view.read_ui(|ui| ui.input_text(input).map(str::to_string)).flatten().expect("an input");
        // SAFETY: the view follows the protocol.
        let client = unsafe { view.as_text_client() };
        let string = NSString::from_text;
        let range = |location, length| NSRange { location, length };
        // SAFETY: every text is a string.
        unsafe {
            client.insert_text(string("e").as_object(), no_range());
            client.insert_text(string("\u{e9}").as_object(), range(0, 1));
            assert_eq!(typed(), "\u{e9}", "the accent replaces the letter");
            assert!(!client.has_marked_text());
            let f7 = Key { name: "f7".into(), ..Default::default() };
            assert_eq!(view.route(&f7), Route::Ui);
            client.set_marked_text(string("ni").as_object(), range(2, 0), no_range());
            assert!(client.has_marked_text());
            assert_eq!(typed(), "\u{e9}ni");
            assert_eq!(view.route(&f7), Route::TextSystem, "it writes the composition in another script");
            client.insert_text(string("\u{4f60}").as_object(), no_range());
        }
        assert!(!client.has_marked_text());
        assert_eq!(typed(), "\u{e9}\u{4f60}");
        // Half a UTF-16 pair does not take the rest of the text with it.
        // SAFETY: the text is a string.
        unsafe { client.insert_text(crate::sys::tests::broken_text().as_object(), range(0, 2)) };
        assert_eq!(typed(), "a\u{fffd}b\u{fffd}");
    }

    #[test]
    fn a_password_is_typed_with_roman_input_sources_and_other_inputs_with_all() {
        let root = div().child(text_input("").password()).child(text_input(""));
        let mut ui = Ui::new(Box::new(FakeText::default()), size(800., 600.), 1., root);
        ui.prepare();
        let inputs = ui.children(ui.root()).to_vec();
        let view = view_of(ui);
        let context = view.input_context().expect("a view that takes text has one");
        let is_roman = || {
            let allowed = context.allowed_sources()?;
            let is_it = |one: &Retained<Object>| one.downcast_ref::<NSString>() == Some(appkit::roman_input_sources());
            Some(allowed.iter().count() == 1 && allowed.iter().all(|one| is_it(&one)))
        };
        for _ in 0..2 {
            view.act(|ui| ui.focus(inputs[0]));
            assert_eq!(is_roman(), Some(true));
            view.act(|ui| ui.set_password_shown(inputs[0], true));
            assert_eq!(is_roman(), Some(true), "a password that is shown is one too");
            view.act(|ui| ui.focus(inputs[1]));
            assert_eq!(is_roman(), None);
        }
        view.act(|ui| ui.focus(inputs[0]));
        view.act(Ui::blur);
        assert_eq!(is_roman(), None);
    }

    #[test]
    fn a_control_click_and_the_right_button_press_the_secondary_one() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let log = seen.clone();
        let root = div().size_full().on_press(move |_, _, press| {
            log.borrow_mut().push((press.button, press.modifiers.control));
            true
        });
        let mut ui = Ui::new(Box::new(FakeText::default()), size(800., 600.), 1., root);
        ui.prepare();
        let view = view_of(ui);
        let event = |kind, flags| {
            let at = CGPoint { x: 10., y: 10. };
            NSEvent::mouse_event(kind, at, flags, 0., 0, None, 0, 1, 1.).expect("an event")
        };
        let none = NSEventModifierFlags(0);
        view.mouse_down(&event(NSEventType::LeftMouseDown, none));
        view.mouse_down(&event(NSEventType::LeftMouseDown, NSEventModifierFlags::Control));
        view.right_mouse_down(&event(NSEventType::RightMouseDown, none));
        let (primary, secondary) = (PointerButton::Primary, PointerButton::Secondary);
        assert_eq!(*seen.borrow(), [(primary, false), (secondary, true), (secondary, false)]);
    }

    #[test]
    fn a_wake_asked_for_outside_a_frame_is_planned_and_outlives_other_frames() {
        let (soon, late) = (Duration::from_secs(1800), Duration::from_secs(3600));
        let (view, start) = (view_of(page()), Instant::now());
        view.frame();
        view.frame();
        assert_eq!(planned(&view), None, "the page rests");
        view.act(|ui| ui.wake_at(start + late));
        assert_eq!(planned(&view), Some(start + late));
        view.act(|ui| ui.request_frame());
        view.frame();
        view.frame();
        assert_eq!(planned(&view), Some(start + late), "a frame before it does not end the wait");
        view.act(|ui| ui.wake_at(start + soon));
        assert_eq!(planned(&view), Some(start + soon));
    }

    #[test]
    fn a_timer_that_fires_while_the_state_is_in_use_is_set_again() {
        let view = view_of(page());
        view.frame();
        view.frame();
        view.act(|ui| ui.wake_at(Instant::now()));
        let guard = view.hold_state();
        let timer = guard.as_ref().and_then(|st| st.timer.as_ref()).expect("a timer").1.clone();
        view.wake(&timer);
        // The system does it to each timer that has fired.
        timer.invalidate();
        drop(guard);
        view.act(|_| {});
        assert!(view.hold_state().as_ref().and_then(|st| st.timer.as_ref()).expect("a timer").1.is_valid());
    }

    #[test]
    fn a_window_on_no_display_runs_its_app_at_the_wake() {
        let view = view_of(page());
        view.set_visible(false);
        view.act(|ui| ui.wake_at(Instant::now()));
        let frames = || view.hold_state().as_ref().map(|st| (st.frames, st.timer.clone())).expect("the state");
        let (before, timer) = frames();
        view.wake(&timer.expect("a timer").1);
        let (after, timer) = frames();
        assert_eq!(after, before + 1);
        assert!(timer.is_none(), "the frame reached the wake");
    }

    #[test]
    fn the_caret_plans_its_next_blink() {
        let mut ui = page();
        let input = ui.append(ui.root(), text_input("abc").w(100.)).expect("the root is live");
        ui.focus(input);
        let view = view_of(ui);
        view.frame();
        view.frame();
        assert!(planned(&view).is_some());
    }
}
