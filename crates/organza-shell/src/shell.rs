//! Everything of a window that needs no window: the events a platform gives
//! (pointer, wheel, keys, text input, size, focus) and the frame clock that
//! says when to draw. The window translates its events to these calls, and
//! a headless app uses the same shell.

use std::time::{Duration, Instant};

use organza::{
    App, EditCommand, Event, FileDialog, FileDialogId, FrameInfo, Key, Menu, Point, PointerButton, Size, Trim, Ui,
    WindowCommand,
};

use crate::keys;
use crate::touch::Fingers;

/// The lines of a wheel step, in logical pixels.
const LINE: f32 = 40.;

/// A display tick, until the window says how often its display shows a frame, and while the page is hidden.
const TICK: Duration = Duration::from_micros(16_667);

/// How long a window rests, or is hidden, before it gives memory back. Long
/// enough that a pause in typing or a switch between windows costs nothing.
const REST: Duration = Duration::from_secs(2);

/// A key the platform reports: its name and the text it types, if any.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KeyPress {
    /// The key: one of the names of [`organza::Key`], or the character it types.
    pub key: KeyName,
    /// The text the press types, if it types any. Control characters are never inserted.
    pub text: Option<String>,
}

/// The name of a key.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyName {
    /// A key that is not a character, by one of the names of [`organza::KEY_NAMES`].
    Named(&'static str),
    /// A key that types a character, by the character.
    Character(String),
}

/// The modifier keys held.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Modifiers {
    /// Shift.
    pub shift: bool,
    /// Control. Organza's Command: the main shortcut key on every platform.
    pub control: bool,
    /// Alt, organza's Option.
    pub alt: bool,
}

/// A wheel movement, with positive values for a wheel turned up or to the left.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wheel {
    /// Lines: each is 40 logical pixels.
    Lines {
        /// Sideways.
        x: f32,
        /// Up and down.
        y: f32,
    },
    /// Logical pixels, as the platform gives them.
    Pixels(Point),
}

/// How far from its edge a window without decorations is resized, in logical pixels of the display.
const EDGE: f32 = 5.;

/// How far along an edge its corners reach.
const CORNER: f32 = 14.;

/// An edge or a corner of the window, by which the user resizes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    /// The top edge.
    Top,
    /// The bottom edge.
    Bottom,
    /// The left edge.
    Left,
    /// The right edge.
    Right,
    /// The top left corner.
    TopLeft,
    /// The top right corner.
    TopRight,
    /// The bottom left corner.
    BottomLeft,
    /// The bottom right corner.
    BottomRight,
}

/// What the window does next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    /// Draw the page now.
    Draw,
    /// Nothing is due: sleep until the next event.
    Wait,
    /// Nothing is due until this time: sleep until then, then ask again.
    WaitUntil(Instant),
}

/// A window's app and page, with the state that its events change.
pub struct Shell {
    ui: Ui,
    app: Box<dyn App>,
    menus: Vec<Menu>,
    modifiers: Modifiers,
    /// The size and scale of the window, without the zoom of the page.
    size: Size,
    scale: f32,
    /// The pointer's last place in the window, without the zoom of the page.
    pointer: Point,
    /// Whether the main button is down.
    held: bool,
    /// Whether the window lost the focus since the press, so that its release may never come.
    lost: bool,
    /// Whether the user resizes the window by the edges of the page.
    edges: bool,
    /// The edge the pointer is on. The page does not see the pointer there.
    edge: Option<Edge>,
    closed: bool,
    frames: u64,
    tick: bool,
    running: bool,
    /// When the last draw was, or was due: see `draw_time`.
    last_draw: Option<Instant>,
    min_interval: Option<Duration>,
    /// The time between two frames of the display.
    refresh: Duration,
    /// Whether the platform says that some part of the window is on the screen.
    visible: bool,
    /// Whether the last turn found the page hidden.
    was_hidden: bool,
    /// When to look whether there is memory to give back.
    trim_at: Option<Instant>,
    pub(crate) fingers: Fingers,
}

impl Shell {
    /// A shell for `ui`, which runs `app` and has the shortcuts of `menus`.
    pub fn new(ui: Ui, app: Box<dyn App>, menus: Vec<Menu>) -> Shell {
        let (size, scale) = (ui.viewport(), ui.scale());
        let mut shell = Shell {
            ui,
            app,
            menus,
            modifiers: Modifiers::default(),
            size,
            scale,
            pointer: Point { x: 0., y: 0. },
            held: false,
            lost: false,
            edges: false,
            edge: None,
            closed: false,
            frames: 0,
            tick: false,
            running: false,
            last_draw: None,
            min_interval: None,
            refresh: TICK,
            visible: true,
            was_hidden: false,
            trim_at: None,
            fingers: Fingers::default(),
        };
        shell.fit_page();
        shell
    }

    /// The page, to read it.
    pub fn page(&self) -> &Ui {
        &self.ui
    }

    /// The page, to read it or change it between events, as a test does.
    pub fn ui(&mut self) -> &mut Ui {
        &mut self.ui
    }

    /// The number of frames run so far.
    pub fn frames(&self) -> u64 {
        self.frames
    }

    /// Caps how often [`Shell::turn`] draws at `fps` frames a second. None is no cap. Two draws can be nearer to each
    /// other than that when the first one was late, by half the time between two at most.
    pub fn set_max_fps(&mut self, fps: Option<f32>) {
        self.min_interval = fps.filter(|fps| *fps > 0.).map(|fps| Duration::from_secs_f64(1. / f64::from(fps)));
    }

    /// How many frames a second the display of the window shows. A page that asks for ticks gets
    /// that many, also of those in which it draws nothing. It is 60 until this is called, and for
    /// a display that does not say.
    pub fn set_refresh_rate(&mut self, hertz: Option<f32>) {
        let hertz = hertz.filter(|hertz| hertz.is_finite() && *hertz >= 1.);
        self.refresh = hertz.map_or(TICK, |hertz| Duration::from_secs_f64(1. / f64::from(hertz)));
    }

    /// Whether the window has no border of its own, so that the user resizes it
    /// by the edges and corners of the page. False until this is called.
    pub fn set_edges(&mut self, edges: bool) {
        self.edges = edges;
    }

    /// The edge the pointer is on, when the window is resized by its edges. It
    /// has none while it is maximized, or while a press on the page is held and the window has the focus.
    pub fn edge(&self) -> Option<Edge> {
        self.edge
    }

    /// What the page asked of the window since the last call.
    pub fn take_commands(&mut self) -> Vec<WindowCommand> {
        let commands = self.ui.take_window_commands();
        if commands.contains(&WindowCommand::Move) {
            // The system has the button now, and may not say when it is released.
            self.held = false;
        }
        commands
    }

    /// The drag of [`Ui::take_files_out`] is over. The system had the release of the button.
    pub fn files_out_ended(&mut self) {
        self.held = false;
        self.ui.files_out_ended();
    }

    /// The next dialog of the system to show for the page. Its answer goes to [`Ui::answer_file_dialog`].
    pub fn take_file_dialog(&mut self) -> Option<(FileDialogId, FileDialog)> {
        self.ui.take_file_dialog()
    }

    /// Whether the window is maximized now.
    pub fn set_maximized(&mut self, maximized: bool) {
        self.edge = self.edge.filter(|_| !maximized);
        self.ui.set_window_maximized(maximized);
    }

    /// Lays the page out for the size of the window and the zoom the app asked for.
    pub fn fit_page(&mut self) {
        self.ui.set_window(self.size, self.scale);
    }

    /// The pointer's last place on the page.
    pub(crate) fn place(&self) -> Point {
        self.ui.window_to_page(self.pointer)
    }

    /// The pointer moved to `pos`, in logical pixels of the display.
    pub fn pointer_moved(&mut self, pos: Point) {
        self.ui.set_pointer_is_finger(false);
        self.move_pointer(pos);
    }

    /// Moves the pointer, whether it is one or a finger.
    pub(crate) fn move_pointer(&mut self, pos: Point) {
        self.pointer = pos;
        let resizes = self.edges && (!self.held || self.lost) && !self.ui.window_maximized();
        let edge = if resizes { edge_at(self.size, pos) } else { None };
        let was = std::mem::replace(&mut self.edge, edge);
        if edge.is_none() {
            self.dispatch(Event::MouseMove { pos: self.place() });
        } else if was.is_none() {
            self.dispatch(Event::MouseExit);
        }
    }

    /// The pointer left the window.
    pub fn pointer_left(&mut self) {
        self.edge = None;
        self.dispatch(Event::MouseExit);
    }

    /// The main button was pressed or released at the pointer's place. A press
    /// on an edge is not for the page: it returns the edge, and the window
    /// starts to be resized by it.
    pub fn button(&mut self, pressed: bool) -> Option<Edge> {
        // A press of the page whose release comes after all ends on the page, even on an edge.
        let ends = !pressed && self.held;
        if self.edge.is_some() && !ends {
            self.held = false;
            return self.edge.filter(|_| pressed);
        }
        self.held = pressed;
        self.lost = false;
        let pos = self.place();
        if pressed {
            self.end_composition_away_from(pos);
            self.dispatch(Event::MouseDown { pos });
        } else {
            self.dispatch(Event::MouseUp { pos });
            if self.edge.is_some() {
                self.dispatch(Event::MouseExit);
            }
        }
        None
    }

    /// Another button than the main one was pressed at the pointer's place. On
    /// an edge that resizes the window it is not for the page. Returns whether
    /// the window should show the menu of the system there: the page left the
    /// secondary button on its title bar to it.
    pub fn other_button(&mut self, button: PointerButton) -> bool {
        if self.edge.is_some() {
            return false;
        }
        let pos = self.place();
        let is_title = button == PointerButton::Secondary && self.edges && self.ui.moves_window(pos);
        !self.dispatch(Event::ButtonDown { pos, button }) && is_title
    }

    /// Whether `pos`, in logical pixels of the display, is on the page's button
    /// that maximizes the window, and not on an edge that resizes it.
    pub fn is_maximize_button_at(&self, pos: Point) -> bool {
        let resizes = self.edges && !self.ui.window_maximized() && edge_at(self.size, pos).is_some();
        !resizes && self.ui.is_maximize_button_at(self.ui.window_to_page(pos))
    }

    /// The wheel moved. Shift turns a vertical movement sideways.
    pub fn wheel(&mut self, wheel: Wheel) {
        let wheel = match wheel {
            Wheel::Pixels(p) => Wheel::Pixels(self.ui.window_to_page(p)),
            lines => lines,
        };
        let delta = wheel_delta(wheel, self.modifiers.shift);
        let pos = self.place();
        self.dispatch(Event::Scroll { pos, delta });
    }

    /// The modifier keys that are held now. The page has them in [`Ui::modifiers`].
    pub fn modifiers(&mut self, modifiers: Modifiers) {
        self.modifiers = modifiers;
        self.ui.set_modifiers(keys::held(modifiers));
    }

    /// A key was pressed. With a text input focused, the key edits it or types
    /// into it, unless it has [`organza::El::keys_first`] and its handler uses the key. Without one, copy and select all act on the text selected on the
    /// page. Otherwise, or when the input does not use the key, it goes to
    /// [`Ui::key`], then [`App::key`], then the menu item with its shortcut.
    /// Returns whether one of them used it.
    pub fn key(&mut self, press: &KeyPress) -> bool {
        keys::edit_by_key(&mut self.ui, press, self.modifiers)
            || self.press_key(&keys::organza_key(press, self.modifiers))
    }

    /// Gives a organza key to the page, the app and the menus, in that order.
    pub fn press_key(&mut self, key: &Key) -> bool {
        if key.name == "tab" {
            self.end_composition();
        }
        organza::press(&mut self.ui, self.app.as_mut(), &self.menus, key)
    }

    /// The input method is composing `text`, with the selection `cursor` as
    /// byte offsets in it. Empty text ends the composition and removes it.
    pub fn preedit(&mut self, text: &str, cursor: Option<(usize, usize)>) {
        if text.is_empty() {
            if self.composing() {
                self.ui.edit(EditCommand::Mark { text: String::new(), selected: 0..0 });
                self.ui.edit(EditCommand::Unmark);
            }
            return;
        }
        let selected = cursor.map_or(text.len()..text.len(), |(start, end)| start..end);
        self.ui.edit(EditCommand::Mark { text: text.to_string(), selected });
    }

    /// The input method committed `text`, which replaces the composition.
    pub fn commit(&mut self, text: &str) {
        self.ui.edit(EditCommand::Insert(text.to_string()));
    }

    /// The window's focus changed. Losing it ends a composition, which keeps its
    /// text, and lets go of the modifier keys: their release goes to another window.
    pub fn focus_changed(&mut self, focused: bool) {
        if !focused {
            self.lost = true;
            self.modifiers(Modifiers::default());
            self.end_composition();
        }
    }

    /// The window's size in logical pixels of the display and its scale
    /// changed. Layout runs again, and a frame is drawn.
    pub fn resized(&mut self, size: Size, scale: f64) {
        (self.size, self.scale) = (size, scale as f32);
        // The pointer may not have moved, as after a resize by the left edge.
        self.edge = self.edge.and_then(|_| edge_at(size, self.pointer));
        self.fit_page();
        self.ui.request_frame();
    }

    /// The window can be seen, or no longer: it is covered or minimized. A
    /// hidden one runs the app for its wake times and ticks and draws nothing.
    pub fn set_visible(&mut self, visible: bool) {
        if self.visible != visible {
            self.visible = visible;
            self.trim_at = None;
            self.ui.request_frame();
        }
    }

    /// Whether nobody can see the page.
    fn hidden(&self) -> bool {
        !self.visible || !has_pixels(self.ui.viewport())
    }

    /// Runs a job that the app queued for the page.
    pub fn run_job(&mut self, job: impl FnOnce(&mut Ui)) {
        job(&mut self.ui);
        if self.hidden() {
            // No frame comes to clean up after what it changed.
            self.trim_at.get_or_insert_with(|| Instant::now() + REST);
        }
    }

    /// When [`Shell::trim`] has something to do. The window sleeps no longer than that.
    pub fn trim_at(&self) -> Option<Instant> {
        self.trim_at
    }

    /// Gives the memory of the page back when that is due at `now`: a moment
    /// after the last frame, or after the window was hidden. Returns how much
    /// the renderer gives back with it.
    pub fn trim(&mut self, now: Instant) -> Option<Trim> {
        self.trim_at.take_if(|at| *at <= now)?;
        let how = if self.hidden() {
            Trim::Hidden
        } else if self.ui.wants_frame() || self.running {
            // The frame to come sets the next time.
            return None;
        } else {
            Trim::Idle
        };
        self.ui.trim_memory(how);
        Some(how)
    }

    /// The window must draw its page again, as when it was uncovered.
    pub fn request_frame(&mut self) {
        self.ui.request_frame();
    }

    /// The frame that the window is due to run at `now`. The app runs its frame
    /// while a frame is wanted, while the last frame wanted one, when a tick was
    /// asked for, or when a wake time is due. A page with no pixels runs a frame
    /// only for a due wake time or a tick, and then waits for the next one. A [`Turn::Draw`]
    /// comes with the page laid out, ready to be drawn. Nothing runs after [`Shell::close`].
    pub fn turn(&mut self, now: Instant) -> Turn {
        if self.closed {
            return Turn::Wait;
        }
        self.fit_page();
        self.turn_fingers(now);
        let due = self.ui.next_wake().is_some_and(|at| at <= now);
        if self.hidden() {
            self.fingers.stop();
            let first = !std::mem::replace(&mut self.was_hidden, true);
            let runs = due || self.tick;
            if runs {
                self.run_frame(now);
            }
            if first || runs {
                self.trim_at.get_or_insert(now + REST);
            }
            return if self.tick { Turn::WaitUntil(now + TICK) } else { self.idle() };
        }
        self.was_hidden = false;
        let frame_wanted = self.ui.wants_frame() || self.running;
        if !(frame_wanted || self.tick || due) {
            return self.idle();
        }
        let paced = self.last_draw.zip(self.min_interval).map(|(last, gap)| last + gap).filter(|next| now < *next);
        if let Some(next) = paced.filter(|_| frame_wanted) {
            return Turn::WaitUntil(next);
        }
        self.run_frame(now);
        if self.ui.wants_frame() {
            self.ui.prepare();
            self.last_draw = Some(self.draw_time(now));
            self.trim_at = Some(now + REST);
            return Turn::Draw;
        }
        if self.tick {
            return Turn::WaitUntil(now + self.refresh);
        }
        self.idle()
    }

    /// The time that the draw at `now` counts from for the next one. A system wakes a program a little late, so a draw
    /// that is up to half a gap late counts from when it was due: else the delays would add up, and with a cap of 60 there
    /// would be 58.
    fn draw_time(&self, now: Instant) -> Instant {
        let due = self.last_draw.zip(self.min_interval).map(|(last, gap)| (last + gap, last + gap + gap / 2));
        due.filter(|&(due, latest)| due <= now && now <= latest).map_or(now, |(due, _)| due)
    }

    /// Runs one app frame at `now`. The page is laid out when it is drawn.
    pub fn run_frame(&mut self, now: Instant) {
        self.frames += 1;
        self.ui.start_frame(now);
        self.app.frame(&mut self.ui, &FrameInfo { frame: self.frames, time: now });
        self.tick = self.ui.take_tick();
        self.running = self.ui.wants_frame();
        self.fit_page();
    }

    /// Asks the app whether the window may close now.
    pub fn may_close(&mut self) -> bool {
        self.closed || self.app.may_close(&mut self.ui)
    }

    /// Runs the app's closing callback, once, before the window or process ends.
    pub fn close(&mut self) {
        if !std::mem::replace(&mut self.closed, true) {
            self.app.closing(&mut self.ui);
        }
    }

    fn idle(&self) -> Turn {
        let due = [self.ui.next_wake(), self.fingers.due()].into_iter().flatten().min();
        due.map_or(Turn::Wait, Turn::WaitUntil)
    }

    fn dispatch(&mut self, event: Event) -> bool {
        self.ui.advance_to(Instant::now());
        self.ui.dispatch(event)
    }

    fn composing(&self) -> bool {
        self.ui.focused_input().and_then(|id| self.ui.input_marked(id)).is_some()
    }

    /// Ends the composition of the focused input, which keeps its text.
    fn end_composition(&mut self) {
        if self.composing() {
            self.ui.edit(EditCommand::Unmark);
        }
    }

    /// Ends the composition when a press at `pos` lands outside the focused input.
    fn end_composition_away_from(&mut self, pos: Point) {
        let inside = self.ui.focused_input().and_then(|id| self.ui.bounds(id)).is_some_and(|rect| rect.contains(pos));
        if !inside {
            self.end_composition();
        }
    }
}

/// The content's wheel delta for `wheel`: positive x scrolls right and positive
/// y scrolls down, so a wheel turned up gives a negative y. Shift turns the
/// vertical part sideways.
fn wheel_delta(wheel: Wheel, shift: bool) -> Point {
    let (x, y) = match wheel {
        Wheel::Lines { x, y } => (x * LINE, y * LINE),
        Wheel::Pixels(p) => (p.x, p.y),
    };
    let (mut x, mut y) = (-x, -y);
    if shift {
        x += y;
        y = 0.;
    }
    Point { x, y }
}

/// The edge or corner of a window of `size` that `pos` is on, if any.
fn edge_at(size: Size, pos: Point) -> Option<Edge> {
    let Point { x, y } = pos;
    if !(x >= 0. && y >= 0. && x < size.w && y < size.h) {
        return None;
    }
    let (right, bottom) = (size.w - x, size.h - y);
    if x.min(y).min(right).min(bottom) >= EDGE {
        return None;
    }
    // On an edge, a corner is as near as `CORNER` to both of its edges.
    Some(match (x.min(right) < CORNER, y.min(bottom) < CORNER, x < right, y < bottom) {
        (true, true, true, true) => Edge::TopLeft,
        (true, true, false, true) => Edge::TopRight,
        (true, true, true, false) => Edge::BottomLeft,
        (true, true, false, false) => Edge::BottomRight,
        (true, false, left, _) => {
            if left {
                Edge::Left
            } else {
                Edge::Right
            }
        }
        (_, _, _, top) => {
            if top {
                Edge::Top
            } else {
                Edge::Bottom
            }
        }
    })
}

/// Whether a page of this size has any pixels to draw into.
fn has_pixels(size: Size) -> bool {
    size.w > 0. && size.h > 0.
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use organza::text::FakeText;
    use organza::{Cursor, KeyModifiers, MenuItem, NodeId, div, size, text_input};

    use super::*;

    fn shell_with(root: organza::El, app: Box<dyn App>, menus: Vec<Menu>) -> Shell {
        let mut ui = Ui::new(Box::new(FakeText::default()), size(400., 300.), 1., root);
        ui.prepare();
        Shell::new(ui, app, menus)
    }

    fn empty() -> Shell {
        shell_with(div().size_full(), Box::new(()), Vec::new())
    }

    /// A page with one text input that holds `text`, focused.
    fn with_input(text: &str) -> (Shell, NodeId) {
        with_input_and_menus(text, Vec::new())
    }

    fn with_input_and_menus(text: &str, menus: Vec<Menu>) -> (Shell, NodeId) {
        let mut shell = shell_with(div().size_full(), Box::new(()), menus);
        let root = shell.ui().root();
        let input = shell.ui().append(root, text_input(text).w(200.).h(40.)).expect("appended");
        shell.ui().focus(input);
        shell.ui().prepare();
        (shell, input)
    }

    fn character(text: &str) -> KeyPress {
        KeyPress { key: KeyName::Character(text.into()), text: Some(text.into()) }
    }

    fn named(name: &'static str) -> KeyPress {
        KeyPress { key: KeyName::Named(name), text: None }
    }

    #[test]
    fn an_input_that_wants_its_keys_first_gets_them_before_they_type_or_edit() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let s = seen.clone();
        let mut shell = empty();
        let el = text_input("").w(200.).h(40.).keys_first().on_key(move |_, _, key| {
            s.borrow_mut().push((key.name.clone(), key.command));
            key.command || key.name == "up"
        });
        let root = shell.ui().root();
        let input = shell.ui().append(root, el).expect("appended");
        shell.ui().focus(input);
        shell.ui().prepare();
        assert!(shell.key(&character("a")));
        assert!(shell.key(&named("up")));
        shell.modifiers(control());
        assert!(shell.key(&character("v")), "Control-V does not paste");
        assert_eq!(text_of(&mut shell, input), "a");
        assert_eq!(*seen.borrow(), [("a".into(), false), ("up".into(), false), ("v".into(), true)]);
    }

    fn control() -> Modifiers {
        Modifiers { control: true, ..Default::default() }
    }

    fn text_of(shell: &mut Shell, input: NodeId) -> String {
        shell.ui().input_text(input).unwrap_or_default().to_string()
    }

    /// A page of 400 by 300 with a bar that moves the window and, in its right
    /// corner, a button of 40 by 30 that counts its clicks. The window has no border.
    fn chrome() -> (Shell, Rc<Cell<u32>>) {
        let clicks = Rc::new(Cell::new(0));
        let counter = clicks.clone();
        let close = div().absolute().right(0.).top(0.).w(40.).h(30.).on_click(move |ui: &mut Ui, _| {
            counter.set(counter.get() + 1);
            ui.close_window();
        });
        let bar = div().w_full().h(30.).window_drag().child(close);
        let mut shell = shell_with(div().size_full().child(bar), Box::new(()), Vec::new());
        shell.set_edges(true);
        (shell, clicks)
    }

    fn at(shell: &mut Shell, x: f32, y: f32) -> Option<Edge> {
        shell.pointer_moved(Point { x, y });
        shell.edge()
    }

    #[test]
    fn the_window_is_resized_by_its_edges_and_corners() {
        let (mut shell, _) = chrome();
        let places = [
            (200., 2., Some(Edge::Top)),
            (200., 298., Some(Edge::Bottom)),
            (2., 150., Some(Edge::Left)),
            (398., 150., Some(Edge::Right)),
            (2., 10., Some(Edge::TopLeft)),
            (10., 2., Some(Edge::TopLeft)),
            (390., 1., Some(Edge::TopRight)),
            (1., 290., Some(Edge::BottomLeft)),
            (399., 299., Some(Edge::BottomRight)),
            (10., 10., None),
            (200., 150., None),
            (-1., 150., None),
            (400., 150., None),
        ];
        for (x, y, edge) in places {
            assert_eq!(at(&mut shell, x, y), edge, "at {x}, {y}");
            assert_eq!(shell.button(true), edge, "a press at {x}, {y}");
            shell.button(false);
        }
    }

    #[test]
    fn a_window_with_a_border_or_a_maximized_one_has_no_edges() {
        let (mut shell, _) = chrome();
        shell.set_edges(false);
        assert_eq!(at(&mut shell, 2., 150.), None);
        shell.set_edges(true);
        assert_eq!(at(&mut shell, 2., 150.), Some(Edge::Left));
        shell.set_maximized(true);
        assert_eq!(shell.edge(), None);
        assert_eq!(at(&mut shell, 3., 150.), None);
    }

    #[test]
    fn a_press_on_an_edge_is_not_for_the_page_and_a_held_press_keeps_it() {
        let (mut shell, clicks) = chrome();
        at(&mut shell, 390., 2.);
        shell.button(true);
        shell.button(false);
        assert_eq!(clicks.get(), 0);
        assert!(shell.ui().pointer().is_none(), "nothing is hovered under the edge");
        at(&mut shell, 380., 15.);
        assert_eq!(shell.button(true), None);
        assert_eq!(at(&mut shell, 390., 2.), None, "the press began on the page");
        shell.button(false);
        assert_eq!(clicks.get(), 1);
        assert_eq!(shell.take_commands(), [WindowCommand::Close]);
    }

    #[test]
    fn the_edges_work_again_after_a_press_whose_release_went_to_another_window() {
        let (mut shell, _) = chrome();
        at(&mut shell, 200., 150.);
        shell.button(true);
        assert_eq!(at(&mut shell, 2., 150.), None);
        shell.focus_changed(false);
        shell.focus_changed(true);
        assert_eq!(at(&mut shell, 2., 150.), Some(Edge::Left));
        assert_eq!(shell.button(true), Some(Edge::Left));
    }

    #[test]
    fn a_release_that_comes_on_an_edge_after_the_focus_went_ends_the_press() {
        let (mut shell, clicks) = chrome();
        at(&mut shell, 380., 15.);
        shell.button(true);
        shell.focus_changed(false);
        assert_eq!(at(&mut shell, 390., 2.), Some(Edge::TopRight));
        assert_eq!(shell.button(false), None);
        assert_eq!(clicks.get(), 1, "the release is for the page, where the press was");
        assert!(shell.ui().pointer().is_none());
        assert_eq!(shell.button(true), Some(Edge::TopRight));
    }

    #[test]
    fn a_resize_keeps_the_edge_that_the_pointer_is_still_on() {
        let (mut shell, _) = chrome();
        at(&mut shell, 2., 150.);
        shell.button(true);
        shell.resized(size(500., 300.), 1.);
        assert_eq!(shell.button(true), Some(Edge::Left));
        at(&mut shell, 498., 150.);
        shell.resized(size(600., 300.), 1.);
        assert_eq!(shell.edge(), None, "the right edge went away from the pointer");
    }

    #[test]
    fn the_edges_work_again_after_a_move_whose_release_never_came() {
        let (mut shell, _) = chrome();
        at(&mut shell, 200., 15.);
        shell.button(true);
        at(&mut shell, 220., 15.);
        assert_eq!(shell.take_commands(), [WindowCommand::Move]);
        assert_eq!(at(&mut shell, 2., 150.), Some(Edge::Left));
    }

    #[test]
    fn the_page_is_zoomed_and_the_pointer_the_wheel_and_the_edges_follow() {
        let (mut shell, clicks) = chrome();
        shell.ui().set_zoom(0.5);
        assert_eq!(shell.turn(Instant::now()), Turn::Draw);
        assert_eq!((shell.ui().viewport(), shell.ui().scale()), (size(800., 600.), 0.5));
        at(&mut shell, 390., 8.);
        assert_eq!(shell.ui().pointer(), Some(Point { x: 780., y: 16. }));
        shell.button(true);
        shell.button(false);
        assert_eq!(clicks.get(), 1, "the button is half as large on the screen");
        assert_eq!(at(&mut shell, 397., 150.), Some(Edge::Right), "an edge is as wide as without the zoom");
        shell.resized(size(200., 100.), 2.);
        assert_eq!((shell.ui().viewport(), shell.ui().scale()), (size(400., 200.), 1.));
    }

    #[test]
    fn a_zoom_set_in_a_frame_shows_in_that_frame() {
        struct Zooms;
        impl App for Zooms {
            fn frame(&mut self, ui: &mut Ui, _: &FrameInfo) {
                ui.set_zoom(2.);
            }
        }
        let mut shell = shell_with(div().size_full(), Box::new(Zooms), Vec::new());
        shell.request_frame();
        assert_eq!(shell.turn(Instant::now()), Turn::Draw);
        assert_eq!(shell.ui().viewport(), size(200., 150.));
    }

    #[test]
    fn typed_text_goes_into_the_focused_input() {
        let (mut shell, input) = with_input("");
        assert!(shell.key(&character("h")));
        assert!(shell.key(&character("i")));
        assert_eq!(text_of(&mut shell, input), "hi");
    }

    #[test]
    fn characters_with_no_focused_input_never_insert_text() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let mut shell = shell_with(div().size_full(), Box::new(Recorder { seen: seen.clone() }), Vec::new());
        assert!(!shell.key(&character("h")));
        assert_eq!(*seen.borrow(), vec!["h".to_string()], "the app still sees the key");
    }

    #[test]
    fn control_characters_are_never_inserted() {
        let (mut shell, input) = with_input("a");
        shell.key(&KeyPress { key: KeyName::Named("escape"), text: Some("\u{1b}".into()) });
        assert_eq!(text_of(&mut shell, input), "a");
    }

    #[test]
    fn control_a_selects_all_and_control_x_cuts_it_back() {
        let (mut shell, input) = with_input("abc");
        shell.modifiers(control());
        shell.key(&character("a"));
        assert_eq!(shell.ui().input_selection(input), Some(0..3));
        shell.key(&character("x"));
        assert_eq!(text_of(&mut shell, input), "");
    }

    #[test]
    fn the_clipboard_copies_and_pastes_through_the_ui() {
        let (mut shell, input) = with_input("abc");
        shell.ui().set_clipboard(Box::new(organza::MemoryClipboard::default()));
        shell.modifiers(control());
        shell.key(&character("a"));
        shell.key(&character("c"));
        shell.key(&named("end"));
        shell.key(&character("v"));
        assert_eq!(text_of(&mut shell, input), "abcabc");
    }

    #[test]
    #[cfg(not(target_vendor = "apple"))]
    fn control_insert_and_shift_insert_do_what_control_c_and_v_do() {
        /// Presses each key with what is held. Returns the text of the focused input then, and what the clipboard has.
        fn after(input: organza::El, presses: [(Modifiers, KeyPress); 4]) -> (String, Option<String>) {
            let mut shell = empty();
            shell.ui().copy_text("before");
            let root = shell.ui().root();
            let input = shell.ui().append(root, input.w(200.).h(40.)).expect("appended");
            shell.ui().focus(input);
            for (held, press) in presses {
                shell.modifiers(held);
                assert!(shell.key(&press), "the input has it");
            }
            (text_of(&mut shell, input), shell.ui().copied_text())
        }

        let refuses =
            || text_input("abc").on_edit(|_, _, edit| !matches!(edit, EditCommand::Copy | EditCommand::Move(..)));
        type Input = fn() -> organza::El;
        let inputs: [(Input, &str, &str); 3] = [
            (|| text_input("abc"), "abcc", "c"),
            (|| text_input("abc").password(), "abcbefore", "before"),
            (refuses, "abc", "c"),
        ];
        for (input, text, copied) in inputs {
            // The last letter is selected and copied, and pasted after itself.
            let presses =
                |copy, paste| [(SHIFT, named("left")), (control(), copy), (Modifiers::default(), named("end")), paste];
            let usual = after(input(), presses(character("c"), (control(), character("v"))));
            let insert = after(input(), presses(named("insert"), (SHIFT, named("insert"))));
            assert_eq!(insert, usual);
            assert_eq!(insert, (text.to_string(), Some(copied.to_string())));
        }
    }

    #[test]
    fn insert_alone_changes_no_input_and_goes_to_the_app() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let mut shell = shell_with(div().size_full(), Box::new(Recorder { seen: seen.clone() }), Vec::new());
        let root = shell.ui().root();
        let input = shell.ui().append(root, text_input("abc").w(200.).h(40.)).expect("appended");
        shell.ui().focus(input);
        shell.key(&named("home"));
        assert!(!shell.key(&named("insert")));
        shell.key(&character("x"));
        assert_eq!(text_of(&mut shell, input), "xabc", "there is no mode that writes over");
        assert_eq!(*seen.borrow(), ["insert"]);
    }

    #[test]
    fn control_z_undoes_and_control_shift_z_or_y_redoes() {
        let (mut shell, input) = with_input("");
        for c in ["a", "b"] {
            shell.key(&character(c));
        }
        shell.modifiers(control());
        shell.key(&character("z"));
        assert_eq!(text_of(&mut shell, input), "");
        shell.modifiers(Modifiers { control: true, shift: true, ..Default::default() });
        shell.key(&character("Z"));
        assert_eq!(text_of(&mut shell, input), "ab");
        shell.modifiers(control());
        shell.key(&character("z"));
        shell.key(&character("y"));
        assert_eq!(text_of(&mut shell, input), "ab");
    }

    #[test]
    fn shift_arrows_extend_the_selection() {
        let (mut shell, input) = with_input("abc");
        shell.key(&named("home"));
        shell.modifiers(Modifiers { shift: true, ..Default::default() });
        shell.key(&named("right"));
        shell.key(&named("right"));
        assert_eq!(shell.ui().input_selection(input), Some(0..2));
    }

    /// A page that is one button, and the modifiers each click of it saw.
    fn clicked_modifiers() -> (Shell, Rc<RefCell<Vec<KeyModifiers>>>) {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let log = seen.clone();
        let button =
            div().size_full().focusable().on_click(move |ui: &mut Ui, _| log.borrow_mut().push(ui.modifiers()));
        let mut shell = shell_with(div().size_full().child(button), Box::new(()), Vec::new());
        at(&mut shell, 200., 150.);
        (shell, seen)
    }

    const SHIFT: Modifiers = Modifiers { shift: true, control: false, alt: false };

    #[test]
    fn a_click_sees_the_modifiers_held_at_its_release() {
        let (mut shell, seen) = clicked_modifiers();
        let none = Modifiers::default();
        let all = Modifiers { shift: true, control: true, alt: true };
        for (press, release) in [(none, none), (SHIFT, SHIFT), (none, SHIFT), (SHIFT, none), (all, control())] {
            shell.modifiers(press);
            shell.button(true);
            shell.modifiers(release);
            shell.button(false);
        }
        let shift = KeyModifiers { shift: true, ..Default::default() };
        let command = KeyModifiers { command: true, ..Default::default() };
        assert_eq!(*seen.borrow(), [Default::default(), shift, shift, Default::default(), command]);
    }

    #[test]
    fn every_button_reaches_the_page_with_the_modifiers_but_not_on_an_edge_that_resizes() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let log = seen.clone();
        let page = div().size_full().on_press(move |_: &mut Ui, _, press| {
            log.borrow_mut().push((press.button, press.modifiers.shift));
            true
        });
        let mut shell = shell_with(page, Box::new(()), Vec::new());
        shell.set_edges(true);
        at(&mut shell, 200., 150.);
        shell.button(true);
        shell.button(false);
        shell.modifiers(SHIFT);
        shell.other_button(PointerButton::Secondary);
        at(&mut shell, 1., 150.);
        shell.other_button(PointerButton::Secondary);
        assert_eq!(*seen.borrow(), [(PointerButton::Primary, false), (PointerButton::Secondary, true)]);
    }

    #[test]
    fn the_secondary_button_asks_for_the_menu_of_the_system_on_a_free_place_of_the_bar_alone() {
        let used = div().absolute().left(0.).top(0.).w(40.).h(30.).on_press(|_: &mut Ui, _, _| true);
        let bar = div().w_full().h(30.).window_drag().child(used);
        let mut shell = shell_with(div().size_full().child(bar), Box::new(()), Vec::new());
        let asks = |shell: &mut Shell, x, y, button| {
            at(shell, x, y);
            shell.other_button(button)
        };
        assert!(!asks(&mut shell, 200., 15., PointerButton::Secondary), "the system draws the title bar");
        shell.set_edges(true);
        assert!(asks(&mut shell, 200., 15., PointerButton::Secondary));
        assert!(!asks(&mut shell, 200., 15., PointerButton::Middle));
        assert!(!asks(&mut shell, 200., 1., PointerButton::Secondary), "an edge");
        assert!(!asks(&mut shell, 20., 15., PointerButton::Secondary), "the page used it");
        assert!(!asks(&mut shell, 200., 150., PointerButton::Secondary), "below the bar");
    }

    #[test]
    fn the_maximize_button_is_where_no_edge_resizes_the_window() {
        let button = div().absolute().right(0.).top(0.).w(40.).h(30.).window_maximize_button();
        let mut shell = shell_with(div().size_full().child(button), Box::new(()), Vec::new());
        shell.set_edges(true);
        let at = |shell: &Shell, x, y| shell.is_maximize_button_at(Point { x, y });
        assert!(at(&shell, 380., 15.) && !at(&shell, 380., 2.) && !at(&shell, 200., 15.));
        shell.set_maximized(true);
        assert!(at(&shell, 380., 2.), "a maximized window has no edges");
        shell.ui().set_zoom(2.);
        shell.fit_page();
        shell.ui().prepare();
        assert!(at(&shell, 330., 40.), "it follows the zoom");
    }

    #[test]
    fn a_window_that_loses_the_keyboard_lets_go_of_the_modifiers() {
        let (mut shell, seen) = clicked_modifiers();
        shell.modifiers(SHIFT);
        shell.focus_changed(false);
        shell.focus_changed(true);
        shell.button(true);
        shell.button(false);
        assert_eq!(*seen.borrow(), [KeyModifiers::default()]);
        assert!(!shell.modifiers.shift, "the wheel does not go sideways either");
        shell.modifiers(SHIFT);
        shell.button(true);
        shell.button(false);
        assert!(seen.borrow()[1].shift, "a Shift pressed after that counts");
    }

    #[test]
    fn enter_and_space_click_with_the_modifiers_held() {
        let (mut shell, seen) = clicked_modifiers();
        shell.ui().focus_next();
        shell.modifiers(SHIFT);
        assert!(shell.key(&named("enter")) && shell.key(&named("space")));
        shell.modifiers(Modifiers::default());
        assert!(shell.key(&named("enter")));
        let shift = KeyModifiers { shift: true, ..Default::default() };
        assert_eq!(*seen.borrow(), [shift, shift, Default::default()]);
    }

    #[test]
    fn control_arrows_and_backspace_work_by_word() {
        let (mut shell, input) = with_input("one two");
        shell.modifiers(control());
        shell.key(&named("backspace"));
        assert_eq!(text_of(&mut shell, input), "one ");
        shell.key(&named("left"));
        shell.key(&named("delete"));
        assert_eq!(text_of(&mut shell, input), " ", "a word delete takes the word, not the space after it");
    }

    #[test]
    fn altgr_types_into_an_input_and_is_not_a_shortcut() {
        let runs = Rc::new(Cell::new(0));
        let counter = runs.clone();
        let at = Key { name: "@".into(), command: true, ..Default::default() };
        let menus = vec![
            Menu::new("File").item(MenuItem::new("At", move |_: &mut Ui| counter.set(counter.get() + 1)).shortcut(at)),
        ];
        let (mut shell, input) = with_input_and_menus("", menus);
        shell.modifiers(Modifiers { control: true, alt: true, ..Default::default() });
        assert!(shell.key(&character("@")));
        assert_eq!(text_of(&mut shell, input), "@");
        assert_eq!(runs.get(), 0);
    }

    /// Records each key it is given and uses none.
    struct Recorder {
        seen: Rc<RefCell<Vec<String>>>,
    }

    impl App for Recorder {
        fn key(&mut self, _ui: &mut Ui, key: &Key) -> bool {
            self.seen.borrow_mut().push(key.name.clone());
            false
        }
    }

    #[test]
    fn page_keys_and_function_keys_go_to_the_app_even_with_an_input_focused() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let root = div().size_full();
        let mut shell = shell_with(root, Box::new(Recorder { seen: seen.clone() }), Vec::new());
        let root = shell.ui().root();
        let input = shell.ui().append(root, text_input("x").w(50.).h(20.)).expect("appended");
        shell.ui().focus(input);
        shell.key(&named("pageup"));
        shell.key(&named("pagedown"));
        shell.key(&named("f5"));
        assert_eq!(*seen.borrow(), ["pageup", "pagedown", "f5"]);
    }

    #[test]
    fn a_menu_shortcut_runs_when_no_input_has_focus() {
        let runs = Rc::new(Cell::new(0));
        let counter = runs.clone();
        let save = Key { name: "s".into(), command: true, ..Default::default() };
        let menus = vec![
            Menu::new("File")
                .item(MenuItem::new("Save", move |_: &mut Ui| counter.set(counter.get() + 1)).shortcut(save)),
        ];
        let mut shell = shell_with(div().size_full(), Box::new(()), menus);
        shell.modifiers(control());
        assert!(shell.key(&character("s")));
        assert_eq!(runs.get(), 1);
    }

    #[test]
    fn the_wheel_scrolls_by_forty_pixels_a_line_with_up_meaning_negative() {
        assert_eq!(wheel_delta(Wheel::Lines { x: 0., y: 1. }, false), Point { x: 0., y: -40. });
        assert_eq!(wheel_delta(Wheel::Lines { x: -1., y: 0. }, false), Point { x: 40., y: 0. });
    }

    #[test]
    fn shift_turns_the_vertical_wheel_sideways() {
        assert_eq!(wheel_delta(Wheel::Lines { x: 0., y: 1. }, true), Point { x: -40., y: 0. });
    }

    #[test]
    fn pixel_wheel_values_pass_through_unscaled() {
        assert_eq!(wheel_delta(Wheel::Pixels(Point { x: 3., y: 5. }), false), Point { x: -3., y: -5. });
    }

    #[test]
    fn an_idle_app_waits_and_is_not_called_again() {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let mut shell = shell_with(div().size_full(), Box::new(Recorder { seen: seen.clone() }), Vec::new());
        let now = Instant::now();
        assert_eq!(shell.turn(now), Turn::Wait);
        assert_eq!(shell.frames(), 0, "no frame runs for an idle app");
        assert_eq!(shell.turn(now + Duration::from_secs(1)), Turn::Wait);
        assert_eq!(shell.frames(), 0);
    }

    #[test]
    fn a_change_made_by_an_event_is_drawn_by_the_next_turn() {
        let (mut shell, _) = with_input("");
        let now = Instant::now();
        assert_ne!(shell.turn(now), Turn::Draw, "a laid-out page with no change is not drawn again");
        shell.key(&character("a"));
        assert_eq!(shell.turn(now), Turn::Draw);
    }

    #[test]
    fn a_page_at_rest_gives_memory_back_once() {
        let mut shell = empty();
        shell.ui().request_frame();
        let start = Instant::now();
        assert_eq!(shell.turn(start), Turn::Draw);
        shell.turn(start);
        assert_eq!(shell.trim_at(), Some(start + REST));
        assert_eq!(shell.trim(start), None, "it only just drew");
        assert_eq!(shell.trim(start + REST), Some(Trim::Idle));
        assert_eq!(shell.trim_at(), None, "a page at rest does not wake the process again");
        assert_eq!(shell.turn(start + REST), Turn::Wait, "the trim asks for no frame");
    }

    #[test]
    fn a_hidden_window_draws_nothing_gives_all_back_and_draws_when_shown() {
        let mut shell = empty();
        shell.ui().request_frame();
        let start = Instant::now();
        shell.turn(start);
        shell.set_visible(false);
        assert_eq!(shell.turn(start), Turn::Wait);
        assert_eq!(shell.trim(start + REST), Some(Trim::Hidden));
        assert_eq!(shell.turn(start + REST), Turn::Wait);
        assert_eq!(shell.trim_at(), None, "it is asked once");
        shell.run_job(|ui| {
            let root = ui.root();
            ui.append(root, div().size(10.));
        });
        assert!(shell.trim_at().is_some(), "a change behind the scenes is cleaned up after");
        shell.set_visible(true);
        assert_eq!(shell.turn(start + REST), Turn::Draw);
    }

    #[test]
    fn a_minimized_window_with_no_size_gives_all_back() {
        let mut shell = empty();
        let start = Instant::now();
        shell.resized(size(0., 0.), 1.);
        assert_eq!(shell.turn(start), Turn::Wait);
        assert_eq!(shell.trim(start + REST), Some(Trim::Hidden));
        shell.resized(size(400., 300.), 1.);
        assert_eq!(shell.turn(start + REST), Turn::Draw);
    }

    #[test]
    fn a_wake_time_sleeps_until_it_and_then_runs_one_frame() {
        struct Timer {
            at: Instant,
            frames: Rc<Cell<u32>>,
        }
        impl App for Timer {
            fn frame(&mut self, ui: &mut Ui, _info: &FrameInfo) {
                self.frames.set(self.frames.get() + 1);
                ui.wake_at(self.at);
            }
        }
        let frames = Rc::new(Cell::new(0));
        let start = Instant::now();
        let at = start + Duration::from_secs(2);
        let mut shell = shell_with(div().size_full(), Box::new(Timer { at, frames: frames.clone() }), Vec::new());
        shell.ui().request_frame();
        assert_eq!(shell.turn(start), Turn::Draw);
        assert_eq!(
            shell.turn(start),
            Turn::WaitUntil(at),
            "the frame after a draw runs once more, and it wants nothing"
        );
        assert_eq!(frames.get(), 2);
        assert_eq!(shell.turn(start), Turn::WaitUntil(at));
        assert_eq!(frames.get(), 2, "waiting runs no frame");
        assert_eq!(shell.turn(at), Turn::WaitUntil(at), "the due wake runs a frame and sets the next one");
        assert_eq!(frames.get(), 3);
    }

    /// Asks for one wake time in its first frame, and counts its frames.
    struct WakeOnce {
        at: Instant,
        asked: bool,
        frames: Rc<Cell<u32>>,
    }

    impl App for WakeOnce {
        fn frame(&mut self, ui: &mut Ui, _info: &FrameInfo) {
            self.frames.set(self.frames.get() + 1);
            if !self.asked {
                self.asked = true;
                ui.wake_at(self.at);
            }
        }
    }

    fn wake_once(start: Instant) -> (Shell, Instant, Rc<Cell<u32>>) {
        let frames = Rc::new(Cell::new(0));
        let at = start + Duration::from_secs(3600);
        let app = WakeOnce { at, asked: false, frames: frames.clone() };
        let mut shell = shell_with(div().size_full(), Box::new(app), Vec::new());
        shell.ui().request_frame();
        (shell, at, frames)
    }

    #[test]
    fn a_wake_time_set_once_stays_until_it_is_due() {
        let start = Instant::now();
        let (mut shell, at, frames) = wake_once(start);
        assert_eq!(shell.turn(start), Turn::Draw);
        assert_eq!(shell.turn(start), Turn::WaitUntil(at), "the frame after the draw does not lose the wake");
        let settled = frames.get();
        assert_eq!(shell.turn(start + Duration::from_secs(1800)), Turn::WaitUntil(at));
        assert_eq!(frames.get(), settled, "no frame before the wake");
        assert_eq!(shell.turn(at + Duration::from_millis(1)), Turn::Wait, "the wake is gone once its frame ran");
        assert_eq!(frames.get(), settled + 1, "exactly one frame at the wake");
        assert_eq!(shell.turn(at + Duration::from_secs(1)), Turn::Wait);
        assert_eq!(frames.get(), settled + 1);
    }

    #[test]
    fn the_caret_blinks_with_nothing_else_going_on_and_an_app_timer_still_counts() {
        let (mut shell, _) = with_input("abc");
        let start = Instant::now();
        let timer = start + Duration::from_millis(1700);
        shell.ui().request_frame();
        shell.ui().wake_at(timer);
        let (mut now, mut drawn, mut woken) = (start, 0, Vec::new());
        loop {
            match shell.turn(now) {
                Turn::Draw => drawn += 1,
                Turn::WaitUntil(at) => {
                    assert!(at > now);
                    now = at;
                    woken.push(at);
                }
                Turn::Wait => break,
            }
        }
        assert_eq!(drawn, 1 + 20, "ten seconds, twice a second");
        assert!(woken.contains(&timer), "the blinks before it do not end the wait for it");
    }

    #[test]
    fn the_earliest_wake_counts() {
        struct Two(Instant, Instant, u32);
        impl App for Two {
            fn frame(&mut self, ui: &mut Ui, _info: &FrameInfo) {
                self.2 += 1;
                match self.2 {
                    1 => ui.wake_at(self.1),
                    2 => ui.wake_at(self.0),
                    _ => {}
                }
            }
        }
        let start = Instant::now();
        let (soon, late) = (start + Duration::from_secs(10), start + Duration::from_secs(20));
        let mut shell = shell_with(div().size_full(), Box::new(Two(soon, late, 0)), Vec::new());
        shell.ui().request_frame();
        shell.turn(start);
        assert_eq!(shell.turn(start), Turn::WaitUntil(soon));
    }

    #[test]
    fn a_timer_asked_for_in_every_frame_outlives_a_wake_before_it() {
        struct Clock(Instant, Rc<Cell<u32>>);
        impl App for Clock {
            fn frame(&mut self, ui: &mut Ui, info: &FrameInfo) {
                if info.time >= self.0 {
                    self.0 += Duration::from_secs(1);
                    self.1.set(self.1.get() + 1);
                }
                ui.wake_at(self.0);
            }
        }
        let (start, ticks) = (Instant::now(), Rc::new(Cell::new(0)));
        let clock = Clock(start + Duration::from_secs(1), ticks.clone());
        let mut shell = shell_with(div().size_full(), Box::new(clock), Vec::new());
        shell.ui().request_frame();
        for tenth in 0..=100 {
            let now = start + Duration::from_millis(100 * tenth);
            if tenth == 35 {
                // News from another thread.
                shell.ui().wake_at(now);
            }
            while shell.turn(now) == Turn::Draw {}
        }
        assert_eq!(ticks.get(), 10);
    }

    #[test]
    fn a_due_wake_runs_its_frame_while_the_page_has_no_pixels() {
        let start = Instant::now();
        let (mut shell, at, frames) = wake_once(start);
        assert_eq!(shell.turn(start), Turn::Draw);
        shell.resized(size(0., 0.), 1.);
        let before = frames.get();
        assert_eq!(shell.turn(start), Turn::WaitUntil(at));
        assert_eq!(frames.get(), before, "a wake that is not due runs no frame");
        assert_eq!(shell.turn(at), Turn::Wait);
        assert_eq!(frames.get(), before + 1, "the due wake ran its frame");
    }

    #[test]
    fn a_tick_runs_a_frame_every_tick_while_the_page_has_no_pixels() {
        struct Ticker(Rc<Cell<u32>>);
        impl App for Ticker {
            fn frame(&mut self, ui: &mut Ui, _info: &FrameInfo) {
                self.0.set(self.0.get() + 1);
                ui.request_tick();
            }
        }
        let frames = Rc::new(Cell::new(0));
        let mut shell = shell_with(div().size_full(), Box::new(Ticker(frames.clone())), Vec::new());
        shell.ui().request_frame();
        let now = Instant::now();
        shell.turn(now);
        shell.resized(size(0., 0.), 1.);
        let before = frames.get();
        assert_eq!(shell.turn(now), Turn::WaitUntil(now + TICK));
        assert_eq!(frames.get(), before + 1);
    }

    #[test]
    fn a_tick_that_draws_nothing_waits_for_the_next_frame_of_the_display() {
        struct Ticker;
        impl App for Ticker {
            fn frame(&mut self, ui: &mut Ui, _info: &FrameInfo) {
                ui.request_tick();
            }
        }
        let mut shell = shell_with(div().size_full(), Box::new(Ticker), Vec::new());
        shell.ui().request_frame();
        let now = Instant::now();
        assert_eq!(shell.turn(now), Turn::Draw);
        let mut wait = |hertz| {
            shell.set_refresh_rate(hertz);
            match shell.turn(now) {
                Turn::WaitUntil(at) => at - now,
                turn => panic!("{turn:?} with nothing to draw"),
            }
        };
        assert_eq!(wait(Some(240.)), Duration::from_secs_f64(1. / 240.));
        assert_eq!(wait(Some(59.94)).as_micros(), 16_683);
        for none in [None, Some(0.), Some(-1.), Some(f32::NAN), Some(f32::INFINITY)] {
            assert_eq!(wait(none), TICK);
        }
        shell.set_refresh_rate(Some(240.));
        shell.set_visible(false);
        assert_eq!(shell.turn(now), Turn::WaitUntil(now + TICK), "a hidden page needs no more");
    }

    #[test]
    fn a_zero_size_draws_nothing_and_a_size_draws_again() {
        let mut shell = empty();
        let now = Instant::now();
        shell.resized(size(0., 0.), 2.);
        assert_eq!(shell.turn(now), Turn::Wait);
        shell.resized(size(0., 0.), 2.);
        shell.resized(size(400., 300.), 2.);
        assert_eq!(shell.turn(now), Turn::Draw);
    }

    #[test]
    fn a_resize_to_the_same_size_and_scale_does_not_panic() {
        let mut shell = empty();
        shell.resized(size(400., 300.), 1.);
        shell.resized(size(400., 300.), 1.);
        assert_eq!(shell.turn(Instant::now()), Turn::Draw);
    }

    #[test]
    fn max_fps_spaces_the_draws() {
        let (mut shell, _) = with_input("");
        shell.set_max_fps(Some(10.));
        shell.ui().request_frame();
        let now = Instant::now();
        assert_eq!(shell.turn(now), Turn::Draw);
        shell.key(&character("a"));
        assert_eq!(shell.turn(now + Duration::from_millis(20)), Turn::WaitUntil(now + Duration::from_millis(100)));
        assert_eq!(shell.turn(now + Duration::from_millis(100)), Turn::Draw);
    }

    #[test]
    fn draws_that_come_late_do_not_lower_the_rate() {
        for seed in 1..200_u64 {
            let mut random = seed;
            let mut next = |below: u64| {
                random = random.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                Duration::from_micros((random >> 33) % below)
            };
            let (mut shell, _) = with_input("");
            shell.set_max_fps(Some(100.));
            // The system wakes the program up to 5 ms late, and once it is away for a while.
            let start = Instant::now();
            let (mut now, mut draws) = (start, vec![]);
            while now < start + Duration::from_secs(1) {
                shell.ui().request_frame();
                now = match shell.turn(now) {
                    Turn::Draw => {
                        draws.push(now);
                        now + next(8000) + Duration::from_millis(if draws.len() == 50 { 95 } else { 0 })
                    }
                    Turn::WaitUntil(at) => at + next(5000),
                    turn => panic!("seed {seed}: {turn:?}"),
                };
            }
            assert!((88..=101).contains(&draws.len()), "seed {seed}: {} draws", draws.len());
            let gap = draws.windows(2).map(|two| two[1] - two[0]).min();
            assert!(gap >= Some(Duration::from_millis(5)), "seed {seed}: {gap:?}");
        }
    }

    #[test]
    fn preedit_shows_the_composition_and_commit_ends_it() {
        let (mut shell, input) = with_input("");
        shell.preedit("ni", Some((1, 2)));
        assert_eq!(text_of(&mut shell, input), "ni");
        assert!(shell.composing());
        shell.commit("你");
        assert_eq!(text_of(&mut shell, input), "你");
        assert!(!shell.composing());
    }

    #[test]
    fn an_empty_preedit_removes_the_composition() {
        let (mut shell, input) = with_input("a");
        shell.preedit("bc", None);
        shell.preedit("", None);
        assert_eq!(text_of(&mut shell, input), "a");
        assert!(!shell.composing());
    }

    #[test]
    fn preedit_with_no_focused_input_does_nothing() {
        let mut shell = empty();
        shell.preedit("x", None);
        shell.commit("y");
        assert!(!shell.composing());
    }

    #[test]
    fn losing_focus_ends_a_composition_and_keeps_its_text() {
        let (mut shell, input) = with_input("");
        shell.preedit("kan", None);
        shell.focus_changed(false);
        assert!(!shell.composing());
        assert_eq!(text_of(&mut shell, input), "kan");
    }

    #[test]
    fn a_press_away_from_the_input_ends_a_composition_and_keeps_its_text() {
        let (mut shell, input) = with_input("");
        let bounds = shell.ui().bounds(input).expect("laid out");
        shell.pointer_moved(Point { x: bounds.x + bounds.w / 2., y: bounds.y + bounds.h / 2. });
        shell.preedit("ka", None);
        shell.pointer_moved(Point { x: 390., y: 290. });
        shell.button(true);
        assert!(!shell.composing());
        assert_eq!(text_of(&mut shell, input), "ka");
    }

    #[test]
    fn a_click_runs_the_handler_under_the_pointer() {
        let clicks = Rc::new(Cell::new(0));
        let counter = clicks.clone();
        let root = div().size_full();
        let mut shell = shell_with(root, Box::new(()), Vec::new());
        let root = shell.ui().root();
        let button = shell
            .ui()
            .append(
                root,
                div()
                    .w(100.)
                    .h(50.)
                    .cursor(Cursor::Pointer)
                    .on_click(move |_: &mut Ui, _: NodeId| counter.set(counter.get() + 1)),
            )
            .expect("appended");
        shell.ui().prepare();
        let centre = shell.ui().bounds(button).expect("laid out").center();
        shell.pointer_moved(centre);
        shell.button(true);
        shell.button(false);
        assert_eq!(clicks.get(), 1);
    }

    /// Counts its frames, and asks for the next one while `asks` says so.
    struct Counting {
        frames: Rc<Cell<u32>>,
        asks: fn(u32) -> bool,
    }

    impl App for Counting {
        fn frame(&mut self, ui: &mut Ui, _info: &FrameInfo) {
            self.frames.set(self.frames.get() + 1);
            if (self.asks)(self.frames.get()) {
                ui.request_frame();
            }
        }
    }

    #[test]
    fn a_frame_that_asks_for_the_next_runs_again_on_every_turn() {
        let frames = Rc::new(Cell::new(0));
        let app = Counting { frames: frames.clone(), asks: |_| true };
        let mut shell = shell_with(div().size_full(), Box::new(app), Vec::new());
        shell.ui().request_frame();
        let now = Instant::now();
        for step in 0..3 {
            assert_eq!(shell.turn(now + Duration::from_millis(20 * step)), Turn::Draw);
        }
        assert_eq!(frames.get(), 3, "one frame per turn");
    }

    #[test]
    fn the_shell_goes_idle_once_a_frame_wants_nothing() {
        let frames = Rc::new(Cell::new(0));
        let app = Counting { frames: frames.clone(), asks: |n| n < 3 };
        let mut shell = shell_with(div().size_full(), Box::new(app), Vec::new());
        shell.ui().request_frame();
        let now = Instant::now();
        let turns: Vec<Turn> = (0..4).map(|_| shell.turn(now)).collect();
        assert_eq!(turns, vec![Turn::Draw, Turn::Draw, Turn::Wait, Turn::Wait]);
        assert_eq!(frames.get(), 3);
    }

    #[test]
    fn a_page_with_no_pixels_runs_no_frame_even_when_one_is_wanted() {
        let frames = Rc::new(Cell::new(0));
        let app = Counting { frames: frames.clone(), asks: |_| true };
        let mut shell = shell_with(div().size_full(), Box::new(app), Vec::new());
        shell.ui().request_frame();
        let now = Instant::now();
        assert_eq!(shell.turn(now), Turn::Draw);
        assert_eq!(frames.get(), 1);
        shell.resized(size(0., 0.), 1.);
        assert_eq!(shell.turn(now), Turn::Wait);
        assert_eq!(shell.turn(now), Turn::Wait);
        assert_eq!(frames.get(), 1, "no frame runs at a size with no pixels");
        shell.resized(size(400., 300.), 1.);
        assert_eq!(shell.turn(now), Turn::Draw);
        assert_eq!(frames.get(), 2, "the frame runs again once the page has a size");
    }

    #[test]
    fn a_redraw_request_draws_a_still_page_again() {
        let mut shell = empty();
        let now = Instant::now();
        assert_eq!(shell.turn(now), Turn::Wait);
        shell.request_frame();
        assert_eq!(shell.turn(now), Turn::Draw);
    }

    #[test]
    fn the_app_is_closed_once_when_asked() {
        struct Closer(Rc<Cell<u32>>);
        impl App for Closer {
            fn closing(&mut self, _ui: &mut Ui) {
                self.0.set(self.0.get() + 1);
            }
        }
        let closed = Rc::new(Cell::new(0));
        let mut shell = shell_with(div().size_full(), Box::new(Closer(closed.clone())), Vec::new());
        shell.close();
        shell.close();
        assert_eq!(closed.get(), 1);
    }

    #[test]
    fn an_app_may_refuse_to_close_until_it_is_closed() {
        struct Unsaved(Rc<Cell<bool>>);
        impl App for Unsaved {
            fn may_close(&mut self, ui: &mut Ui) -> bool {
                ui.request_frame();
                !self.0.get()
            }
        }
        let unsaved = Rc::new(Cell::new(true));
        let mut shell = shell_with(div().size_full(), Box::new(Unsaved(unsaved.clone())), Vec::new());
        assert!(!shell.may_close());
        assert_eq!(shell.turn(Instant::now()), Turn::Draw, "what the app shows then is drawn");
        unsaved.set(false);
        assert!(shell.may_close());
        unsaved.set(true);
        shell.close();
        assert!(shell.may_close(), "it is not asked any more");
        assert!(empty().may_close());
    }

    #[test]
    fn no_frame_runs_after_the_app_is_closed() {
        let mut shell = empty();
        shell.request_frame();
        shell.close();
        assert_eq!(shell.turn(Instant::now()), Turn::Wait);
        assert_eq!(shell.frames(), 0);
    }
}
