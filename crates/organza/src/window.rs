//! The page's part of the window around it: what a handler asks the window to
//! do, the nodes that move it, and the zoom of the interface. The platform
//! takes the commands with [`Ui::take_window_commands`] and tells the page
//! its size with [`Ui::set_window`].

use std::time::Instant;

use crate::el::El;
use crate::file_dialog::FileDialogs;
use crate::geom::{Point, Rect, Size};
use crate::input::Event;
use crate::notification::Notifications;
use crate::picture::Taken;
use crate::text_input::{CLICK_DISTANCE, CLICK_TIME};
use crate::tree::{NONE, Node, Ui};
use crate::windows::{Asked, WindowId};

/// The least and the greatest zoom of [`Ui::set_zoom`].
const ZOOM_RANGE: (f32, f32) = (0.25, 5.);

/// What the page asks its window to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowCommand {
    /// Minimize the window.
    Minimize,
    /// Maximize the window, or give it its size back when it is maximized.
    ToggleMaximize,
    /// Close the window, as the system's close button does.
    Close,
    /// Move the window with the pointer, whose button is down.
    Move,
    /// Show the window before all others, also when it is minimized, and give it the keyboard.
    ToFront,
}

/// A press on a node that moves the window, until it is released or becomes a move.
struct Press {
    at: Point,
    time: Instant,
    held: bool,
}

/// The window as the page knows it.
pub(crate) struct Window {
    pub(crate) id: WindowId,
    commands: Vec<WindowCommand>,
    maximized: bool,
    /// Where the system's buttons are in the window, without the zoom.
    buttons: Option<Rect>,
    /// The zoom the app asked for.
    zoom: f32,
    /// The zoom the page is laid out with: the last one asked for when [`Ui::set_window`] ran.
    applied: f32,
    press: Option<Press>,
    /// Made at the first dialog: most pages ask for none.
    pub(crate) file_dialogs: Option<Box<FileDialogs>>,
    pub(crate) notifications: Option<Box<Notifications>>,
    /// Those who wait for a picture of the page.
    pub(crate) pictures: Vec<Taken>,
    /// What it asked about other windows. Most pages ask nothing.
    pub(crate) asked: Option<Box<Asked>>,
}

impl Default for Window {
    fn default() -> Window {
        Window {
            id: WindowId::unused(),
            commands: Vec::new(),
            maximized: false,
            buttons: None,
            zoom: 1.,
            applied: 1.,
            press: None,
            file_dialogs: None,
            notifications: None,
            pictures: Vec::new(),
            asked: None,
        }
    }
}

impl El {
    /// Makes the node move the window, as a title bar does: a press on it that
    /// moves drags the window, and a double press maximizes the window or gives
    /// it its size back. What is under it moves the window too, except a node
    /// that takes the press itself: one with a click or drag handler, a link, a
    /// text input, and a node that is focusable, selectable or carries a value.
    pub fn window_drag(mut self) -> Self {
        self.0.handlers.get_or_insert_default().window_drag = true;
        self
    }

    /// Tells the system that the node is the button that maximizes the window, in
    /// a page with a title bar of its own. Windows 11 then shows its snap layouts
    /// while the pointer rests there. The click stays the page's: give the node an
    /// [`El::on_click`] with [`Ui::toggle_maximize_window`]. Other systems have
    /// nothing to show, so there it changes nothing.
    pub fn window_maximize_button(mut self) -> Self {
        self.0.handlers.get_or_insert_default().window_maximize_button = true;
        self
    }
}

/// Whether the node moves the window.
fn drags(node: &Node) -> bool {
    node.rare.handlers.as_ref().is_some_and(|h| h.window_drag)
}

/// Whether a press on the node is its own, so that it does not move the window.
fn takes_press(node: &Node) -> bool {
    node.rare.input.is_some()
        || node.focusable
        || node.rare.handlers.as_ref().is_some_and(|h| {
            h.selectable
                || h.on_click.is_some()
                || h.on_drag.is_some()
                || h.drops.as_ref().is_some_and(|d| d.value.is_some())
        })
}

/// What an app asks of its window, from any handler.
impl Ui {
    /// Minimizes the window.
    pub fn minimize_window(&mut self) {
        self.ask_window(WindowCommand::Minimize);
    }

    /// Maximizes the window, or gives it its size back when it is maximized.
    pub fn toggle_maximize_window(&mut self) {
        self.ask_window(WindowCommand::ToggleMaximize);
    }

    /// Shows the window before all others, also when it is minimized, and gives it the keyboard.
    ///
    /// A system lets a program do so when the user just did something in it or clicked on one of its
    /// notifications. Else Windows and most Linux desktops only mark the window as one that wants to be seen.
    pub fn bring_window_to_front(&mut self) {
        self.ask_window(WindowCommand::ToFront);
    }

    /// Closes the window, as the system's close button does: [`crate::App::closing`] runs first.
    pub fn close_window(&mut self) {
        self.ask_window(WindowCommand::Close);
    }

    /// Whether the window is maximized. A frame runs when that changes, so
    /// [`crate::App::frame`] can show it.
    pub fn window_maximized(&self) -> bool {
        self.window.maximized
    }

    /// Where the system shows its own window buttons over the page, which leaves
    /// that place free: see [`crate::WindowOptions::window_buttons`]. None when
    /// there are none, as in full screen. A frame runs when that changes.
    pub fn window_buttons(&self) -> Option<Rect> {
        let zoom = self.window.applied;
        self.window.buttons.map(|r| Rect::new(r.x / zoom, r.y / zoom, r.w / zoom, r.h / zoom))
    }

    /// Draws the whole page `zoom` times as large, on top of the display's
    /// scale: 1 is the normal size. A logical pixel becomes `zoom` times as
    /// large, so [`Ui::viewport`] holds fewer of them, and the window keeps its
    /// size. The page follows at the next frame. It is held between 0.25 and
    /// 5, and a value that is not finite changes nothing.
    pub fn set_zoom(&mut self, zoom: f32) {
        if !zoom.is_finite() {
            return;
        }
        let zoom = zoom.clamp(ZOOM_RANGE.0, ZOOM_RANGE.1);
        if zoom != self.window.zoom {
            self.window.zoom = zoom;
            self.request_frame();
        }
    }

    /// The zoom the app asked for with [`Ui::set_zoom`].
    pub fn zoom(&self) -> f32 {
        self.window.zoom
    }
}

/// For a platform crate: the other side of the window.
impl Ui {
    /// What the page asked of the window since the last call, in order.
    pub fn take_window_commands(&mut self) -> Vec<WindowCommand> {
        std::mem::take(&mut self.window.commands)
    }

    /// Whether a software rasterizer draws the window, on the processor: the app asked for it with
    /// `ORGANZA_SOFTWARE=1`, or the system has no usable GPU. A page can leave out what costs much there, such as
    /// round corners around a large list that scrolls. Only Windows says so; elsewhere it is false.
    ///
    /// Without a GPU the first frame may be drawn before that is known. A frame runs when it changes, so
    /// [`crate::App::frame`] can restyle the page.
    pub fn is_drawn_in_software(&self) -> bool {
        self.drawn_in_software
    }

    /// Tells the page whether a software rasterizer draws its window.
    pub fn set_drawn_in_software(&mut self, software: bool) {
        if self.drawn_in_software != software {
            self.drawn_in_software = software;
            self.request_frame();
        }
    }

    /// Tells the page whether its window is maximized.
    pub fn set_window_maximized(&mut self, maximized: bool) {
        if self.window.maximized != maximized {
            self.window.maximized = maximized;
            self.request_frame();
        }
    }

    /// Tells the page where the system's window buttons are over it, without the zoom.
    pub fn set_window_buttons(&mut self, buttons: Option<Rect>) {
        if self.window.buttons != buttons {
            self.window.buttons = buttons;
            self.request_frame();
        }
    }

    /// Tells the page the size of its window and the device pixels per pixel of
    /// `size`, both without the zoom, and applies the zoom asked for. A
    /// platform that zooms calls it in place of [`Ui::set_viewport`], at each
    /// change of the size and before each frame. Without a change it costs nothing.
    pub fn set_window(&mut self, size: Size, scale: f32) {
        let zoom = self.window.zoom;
        let moved = self.window.applied / zoom;
        self.window.applied = zoom;
        self.set_viewport(Size { w: size.w / zoom, h: size.h / zoom }, scale * zoom);
        if moved != 1. {
            // The pointer stays where it is on the screen, so it is over another place of the page.
            let at = |p: Point| Point { x: p.x * moved, y: p.y * moved };
            self.pointer = self.pointer.map(at);
            self.node_drag_at = at(self.node_drag_at);
        }
    }

    /// The place on the page of the point `p` of the window, which is given without the zoom.
    pub fn window_to_page(&self, p: Point) -> Point {
        let zoom = self.window.applied;
        Point { x: p.x / zoom, y: p.y / zoom }
    }

    /// Where the rectangle `r` of the page is in the window, without the zoom.
    pub fn page_to_window(&self, r: Rect) -> Rect {
        let zoom = self.window.applied;
        Rect::new(r.x * zoom, r.y * zoom, r.w * zoom, r.h * zoom)
    }

    /// Whether the point `pos` of the page is on the button that maximizes the
    /// window: see [`El::window_maximize_button`]. What covers it takes its place.
    pub fn is_maximize_button_at(&self, pos: Point) -> bool {
        let is_button = |n: &Node| n.rare.handlers.as_ref().is_some_and(|h| h.window_maximize_button);
        self.hit_test(pos).is_some_and(|hit| self.nearest(hit.idx, is_button) != NONE)
    }

    /// Keeps `command` for the platform. A command that waits already is not
    /// kept twice, and a second toggle takes the first one back.
    fn ask_window(&mut self, command: WindowCommand) {
        let waits = self.window.commands.iter().position(|c| *c == command);
        match waits {
            Some(i) if command == WindowCommand::ToggleMaximize => {
                self.window.commands.remove(i);
            }
            Some(_) => {}
            None => self.window.commands.push(command),
        }
    }

    /// Whether a press at `pos` moves the window: the nearest node there that
    /// takes a press is one with [`El::window_drag`].
    pub fn moves_window(&self, pos: Point) -> bool {
        let Some(hit) = self.hit_test(pos) else { return false };
        if self.link_at(hit.idx, pos).is_some() {
            return false;
        }
        let n = self.nearest(hit.idx, |n| takes_press(n) || drags(n));
        n != NONE && !takes_press(&self.nodes[n as usize])
    }

    /// A press at `pos`, before the page gets it. The second one in a row on a
    /// node that moves the window toggles the maximized state.
    pub(crate) fn press_window(&mut self, pos: Point) {
        let last = self.window.press.take();
        if !self.moves_window(pos) {
            return;
        }
        let second = last.is_some_and(|last| {
            self.now.saturating_duration_since(last.time) <= CLICK_TIME
                && (last.at.x - pos.x).hypot(last.at.y - pos.y) <= CLICK_DISTANCE
        });
        if second {
            self.ask_window(WindowCommand::ToggleMaximize);
        } else {
            self.window.press = Some(Press { at: pos, time: self.now, held: true });
        }
    }

    /// The pointer moved to `pos`. Returns whether that starts a move of the
    /// window, which ends the press for the page: no click follows it.
    pub(crate) fn move_window(&mut self, pos: Point) -> bool {
        let starts = |p: &mut Press| p.held && (pos.x - p.at.x).hypot(pos.y - p.at.y) > CLICK_DISTANCE;
        if self.window.press.take_if(starts).is_none() {
            return false;
        }
        self.ask_window(WindowCommand::Move);
        self.pressed = NONE;
        self.pressed_link = None;
        self.dispatch(Event::MouseExit);
        true
    }

    /// The button was released: a later move moves no window, and neither does
    /// one the platform has not taken yet, as the system moves a window only
    /// while the button is down.
    pub(crate) fn release_window(&mut self) {
        self.window.commands.retain(|c| *c != WindowCommand::Move);
        if let Some(press) = &mut self.window.press {
            press.held = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;
    use std::time::Duration;

    use super::*;
    use crate::text::FakeText;
    use crate::{Cursor, DragPhase, Overlay, Slot, div, point, rich_text, size, span, text, text_input};

    const BAR: Point = Point { x: 200., y: 10. };

    fn ui(page: El) -> Ui {
        let mut ui = Ui::new(Box::new(FakeText::default()), size(400., 300.), 1., page);
        ui.prepare();
        ui
    }

    /// A page with a title bar of 400 by 30, with `child` at its left.
    fn page(child: El) -> El {
        div().size_full().child(div().w_full().h(30.).window_drag().child(child))
    }

    fn down(ui: &mut Ui, pos: Point) {
        ui.dispatch(Event::MouseMove { pos });
        ui.dispatch(Event::MouseDown { pos });
    }

    fn press_and_move(ui: &mut Ui, pos: Point) -> Vec<WindowCommand> {
        down(ui, pos);
        ui.dispatch(Event::MouseMove { pos: point(pos.x + 20., pos.y) });
        ui.take_window_commands()
    }

    #[test]
    fn a_press_that_moves_drags_the_window_once() {
        let mut ui = ui(page(div()));
        down(&mut ui, BAR);
        ui.dispatch(Event::MouseMove { pos: point(BAR.x + 3., BAR.y) });
        assert!(ui.take_window_commands().is_empty(), "a hand that shakes moves nothing");
        ui.dispatch(Event::MouseMove { pos: point(BAR.x + 5., BAR.y) });
        assert_eq!(ui.take_window_commands(), [WindowCommand::Move]);
        ui.dispatch(Event::MouseMove { pos: point(BAR.x + 50., BAR.y) });
        assert!(ui.take_window_commands().is_empty());
    }

    #[test]
    fn a_move_without_the_button_or_below_the_bar_moves_no_window() {
        let mut ui = ui(page(div()));
        down(&mut ui, BAR);
        ui.dispatch(Event::MouseUp { pos: BAR });
        ui.dispatch(Event::MouseMove { pos: point(300., 10.) });
        assert!(ui.take_window_commands().is_empty());
        assert!(press_and_move(&mut ui, point(200., 100.)).is_empty());
    }

    #[test]
    fn a_move_released_before_the_platform_takes_it_is_none() {
        let mut ui = ui(page(div()));
        down(&mut ui, BAR);
        let pos = point(BAR.x + 40., BAR.y);
        ui.dispatch(Event::MouseMove { pos });
        ui.dispatch(Event::MouseUp { pos });
        assert!(ui.take_window_commands().is_empty());
        assert_eq!(press_and_move(&mut ui, BAR), [WindowCommand::Move]);
    }

    #[test]
    fn a_double_press_toggles_and_a_slow_or_far_one_does_not() {
        let start = Instant::now();
        let double = |gap: u64, second: Point| {
            let mut ui = ui(page(div()));
            ui.advance_to(start);
            down(&mut ui, BAR);
            ui.dispatch(Event::MouseUp { pos: BAR });
            ui.advance_to(start + Duration::from_millis(gap));
            down(&mut ui, second);
            let asked = ui.take_window_commands();
            ui.dispatch(Event::MouseMove { pos: point(300., 10.) });
            (asked, ui.take_window_commands())
        };
        assert_eq!(double(200, BAR), (vec![WindowCommand::ToggleMaximize], vec![]), "and it does not drag");
        assert_eq!(double(900, BAR), (vec![], vec![WindowCommand::Move]));
        assert_eq!(double(200, point(BAR.x + 20., BAR.y)), (vec![], vec![WindowCommand::Move]));
    }

    #[test]
    fn four_fast_presses_toggle_twice() {
        let mut ui = ui(page(div()));
        let mut toggles = 0;
        for _ in 0..4 {
            down(&mut ui, BAR);
            ui.dispatch(Event::MouseUp { pos: BAR });
            toggles += ui.take_window_commands().len();
        }
        assert_eq!(toggles, 2);
    }

    #[test]
    fn a_child_that_takes_the_press_keeps_it() {
        let at = point(10., 10.);
        let sized = |el: El| el.w(40.).h(20.);
        let takers = [
            sized(div()).on_click(|_, _| {}),
            sized(div()).on_drag(|_, _, _| {}),
            sized(div()).focusable(),
            sized(div()).drag_value(1u32),
            sized(text("words")).selectable(),
            sized(text_input("")),
            rich_text([span("a link").link()]).on_span_click(|_, _, _| {}),
        ];
        for (i, taker) in takers.into_iter().enumerate() {
            assert!(press_and_move(&mut ui(page(taker)), at).is_empty(), "taker {i}");
        }
        let plain = sized(text("Title")).cursor(Cursor::Default);
        assert_eq!(press_and_move(&mut ui(page(plain)), at), [WindowCommand::Move]);
    }

    #[test]
    fn a_click_on_a_button_in_the_bar_runs_and_a_drag_clicks_nothing() {
        let clicks = Rc::new(Cell::new(0));
        let (button, whole) = (clicks.clone(), clicks.clone());
        let close = div().w(40.).h(20.).on_click(move |_, _| button.set(button.get() + 1));
        let mut ui = ui(page(close).on_click(move |_, _| whole.set(whole.get() + 100)));
        down(&mut ui, point(10., 10.));
        ui.dispatch(Event::MouseUp { pos: point(10., 10.) });
        assert_eq!(clicks.get(), 1);
        assert_eq!(press_and_move(&mut ui, BAR), [WindowCommand::Move]);
        ui.dispatch(Event::MouseUp { pos: BAR });
        assert_eq!(clicks.get(), 1, "the page around the bar is not clicked by the end of a move");
    }

    #[test]
    fn a_move_ends_the_drag_of_an_ancestor() {
        let phases = Rc::new(Cell::new((0, 0)));
        let seen = phases.clone();
        let mut ui = ui(page(div()).on_drag(move |_, _, e| {
            let (starts, ends) = seen.get();
            seen.set((starts + i32::from(e.phase == DragPhase::Start), ends + i32::from(e.phase == DragPhase::End)));
        }));
        press_and_move(&mut ui, BAR);
        assert_eq!(phases.get(), (1, 1));
    }

    #[test]
    fn the_bar_of_a_selectable_page_selects_nothing() {
        let mut ui = ui(page(text("Title")).selectable());
        assert_eq!(press_and_move(&mut ui, point(10., 10.)), [WindowCommand::Move]);
        assert_eq!(ui.selected_text(), None);
    }

    #[test]
    fn a_modal_covers_the_bar() {
        let mut ui = ui(page(div()));
        ui.open_overlay(div().size(20.), Overlay { modal: true, ..Default::default() });
        ui.prepare();
        assert!(press_and_move(&mut ui, BAR).is_empty());
    }

    #[test]
    fn the_maximize_button_is_where_it_is_seen_with_what_is_in_it() {
        let button = div().w(40.).h(30.).window_maximize_button().child(div().size(10.));
        let mut ui = ui(page(button));
        let at =
            |ui: &Ui| [(5., 5.), (30., 20.), (50., 5.), (5., 40.)].map(|(x, y)| ui.is_maximize_button_at(point(x, y)));
        assert_eq!(at(&ui), [true, true, false, false]);
        ui.open_overlay(div().size(20.), Overlay { modal: true, ..Default::default() });
        ui.prepare();
        assert_eq!(at(&ui), [false; 4], "a modal covers it");
    }

    #[test]
    fn commands_come_in_order_once_and_two_toggles_are_none() {
        let mut ui = ui(div());
        ui.toggle_maximize_window();
        ui.minimize_window();
        ui.minimize_window();
        ui.toggle_maximize_window();
        ui.close_window();
        assert_eq!(ui.take_window_commands(), [WindowCommand::Minimize, WindowCommand::Close]);
        assert!(ui.take_window_commands().is_empty());
    }

    #[test]
    fn the_buttons_of_the_system_keep_their_place_in_the_window_when_the_page_is_zoomed() {
        let mut ui = ui(div());
        assert!(ui.window_buttons().is_none() && !ui.wants_frame());
        let place = Rect::new(18., 16., 60., 14.);
        ui.set_window_buttons(Some(place));
        assert!(ui.window_buttons() == Some(place) && ui.wants_frame());
        ui.set_zoom(2.);
        ui.set_window(size(400., 300.), 1.);
        assert_eq!(ui.window_buttons(), Some(Rect::new(9., 8., 30., 7.)));
    }

    #[test]
    fn a_change_of_what_draws_the_page_asks_for_a_frame() {
        let mut ui = ui(div());
        assert!(!ui.is_drawn_in_software() && !ui.wants_frame());
        ui.set_drawn_in_software(false);
        assert!(!ui.wants_frame());
        ui.set_drawn_in_software(true);
        assert!(ui.is_drawn_in_software() && ui.wants_frame());
    }

    #[test]
    fn a_change_of_the_maximized_state_asks_for_a_frame() {
        let mut ui = ui(div());
        assert!(!ui.window_maximized() && !ui.wants_frame());
        ui.set_window_maximized(true);
        assert!(ui.window_maximized() && ui.wants_frame());
    }

    #[test]
    fn zoom_divides_the_viewport_and_multiplies_the_scale() {
        let half = Slot::default();
        let mut ui = ui(div().size_full().child(div().w_full().h(50.).slot(&half)));
        ui.set_zoom(0.5);
        assert!(ui.wants_frame());
        assert_eq!(ui.viewport(), size(400., 300.), "until the next frame");
        ui.set_window(size(400., 300.), 1.5);
        ui.prepare();
        assert_eq!((ui.viewport(), ui.scale()), (size(800., 600.), 0.75));
        let box_ = ui.bounds(half.get().unwrap()).unwrap();
        assert_eq!((box_.w, box_.h), (800., 50.));
        assert_eq!(ui.page_to_window(box_), Rect::new(0., 0., 400., 25.));
        assert_eq!(ui.window_to_page(point(100., 10.)), point(200., 20.));
    }

    #[test]
    fn a_zoom_out_of_range_is_held_and_one_that_is_no_number_is_ignored() {
        let mut ui = ui(div());
        for (asked, got) in [(0.01, 0.25), (f32::NAN, 0.25), (99., 5.), (f32::INFINITY, 5.), (0.875, 0.875)] {
            ui.set_zoom(asked);
            assert_eq!(ui.zoom(), got);
        }
    }

    #[test]
    fn the_pointer_stays_at_its_place_on_the_screen() {
        let mut ui = ui(div().size_full());
        ui.dispatch(Event::MouseMove { pos: point(100., 60.) });
        ui.set_zoom(2.);
        ui.set_window(size(400., 300.), 1.);
        assert_eq!(ui.pointer(), Some(point(50., 30.)));
        ui.set_window(size(400., 300.), 1.);
        assert_eq!(ui.pointer(), Some(point(50., 30.)), "it moves once");
    }
}
