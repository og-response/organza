//! The title bar and the shadow of a window, for a compositor that draws neither. Each is a surface of its own around
//! that of the page, whose picture comes from memory.

use std::sync::Arc;

use organza_shell::Edge;

use super::picture::Pictures;
use super::protocol::{self as p};
use super::{Arg, Asked, FULLSCREEN, Globals, Id, MAXIMIZED, Proxy, State, TILED, number_of};
use crate::settings;
use crate::title_bar::{self, Button, Buttons, HEIGHT, Look, Pixels, Side, Title};
use crate::window::{Event, Shape};

/// The window has the keyboard: a state of `xdg_toplevel`.
const ACTIVE: u32 = 4;

/// How far from the window its edges can be taken, in points, and how long the corners are.
const EDGE: i32 = 10;
const CORNER: f64 = 16.;

/// How far the pointer goes with its button down before the window goes with it.
const SLACK: f64 = 4.;

/// The longest time between the presses of a double click, in milliseconds.
const DOUBLE: u32 = 400;

/// A surface of the frame.
struct Part {
    surface: Proxy,
    sub: Proxy,
    viewport: Option<Proxy>,
}

/// The size of the page in points, its scale, and what the window is.
#[derive(Clone, Debug, PartialEq)]
struct Drawn {
    size: (i32, i32),
    look: Look,
    is_shown: bool,
    buttons: Arc<Buttons>,
}

/// Where the button of the pointer went down on the bar.
#[derive(Clone, Copy)]
struct Press {
    at: (f64, f64),
    on: Option<Button>,
}

pub(super) struct Frame {
    bar: Part,
    sides: [(Side, Part); 4],
    text: String,
    title: Option<Title>,
    drawn: Option<Drawn>,
    /// What the pointer is over: the bar or a side, and the place in it.
    over: Option<(Option<Side>, (f64, f64))>,
    press: Option<Press>,
    /// When and where the last press was that may be the first of two.
    last: Option<(u32, (f64, f64))>,
}

impl Part {
    fn new(compositor: &Proxy, page: &Proxy, makers: (&Proxy, Option<&Proxy>)) -> Part {
        let surface = compositor.make(p::compositor::CREATE_SURFACE, &[Arg::New]);
        let args = [Arg::New, Arg::Object(&surface), Arg::Object(page)];
        let sub = makers.0.make(p::subcompositor::GET_SUBSURFACE, &args);
        let viewport =
            makers.1.map(|maker| maker.make(p::viewporter::GET_VIEWPORT, &[Arg::New, Arg::Object(&surface)]));
        Part { surface, sub, viewport }
    }

    /// Shows `pixels`, as large as `size` in points, or nothing.
    fn show(&self, pictures: &mut Pictures, pixels: Option<&Pixels>, (width, height): (i32, i32), scale: f64) {
        let surface = &self.surface;
        match pixels {
            Some(pixels) => {
                pictures.show(surface, pixels.size, &pixels.bytes);
                match &self.viewport {
                    Some(viewport) => {
                        viewport.send(p::viewport::SET_DESTINATION, &[Arg::Int(width), Arg::Int(height)]);
                    }
                    None if surface.version() >= 3 => {
                        surface.send(p::surface::SET_BUFFER_SCALE, &[Arg::Int(scale as i32)]);
                    }
                    None => {}
                }
            }
            None => surface.send(p::surface::ATTACH, &[Arg::None, Arg::Int(0), Arg::Int(0)]),
        }
        surface.send(p::surface::COMMIT, &[]);
    }

    fn end(&self) {
        if let Some(viewport) = &self.viewport {
            viewport.send(p::viewport::DESTROY, &[]);
        }
        self.sub.send(p::subsurface::DESTROY, &[]);
        self.surface.send(p::surface::DESTROY, &[]);
    }
}

impl Frame {
    /// The frame of the window of `page`, whose title is `text`. `None` when the compositor cannot show one.
    pub fn new(globals: &Globals, compositor: &Proxy, page: &Proxy, text: &str) -> Option<Frame> {
        let subs = globals.one(&p::SUBCOMPOSITOR)?;
        let viewporter = globals.one(&p::VIEWPORTER);
        let sides = Side::ALL.map(|side| {
            let part = Part::new(compositor, page, (&subs, None));
            part.sub.send(p::subsurface::PLACE_BELOW, &[Arg::Object(page)]);
            (side, part)
        });
        let bar = Part::new(compositor, page, (&subs, viewporter.as_ref()));
        bar.sub.send(p::subsurface::SET_POSITION, &[Arg::Int(0), Arg::Int(-HEIGHT)]);
        let text = text.to_owned();
        Some(Frame { bar, sides, text, title: None, drawn: None, over: None, press: None, last: None })
    }

    /// The part that the surface `id` is.
    fn part(&self, id: Id) -> Option<Option<Side>> {
        if self.bar.surface.id() == id {
            return Some(None);
        }
        self.sides.iter().find(|(_, part)| part.surface.id() == id).map(|(side, _)| Some(*side))
    }

    /// The button that the pointer is over.
    fn button(&self) -> Option<Button> {
        let (None, (x, _)) = self.over? else { return None };
        let drawn = self.drawn.as_ref()?;
        drawn.buttons.at(drawn.size.0 as f32, x as f32)
    }

    /// The edge that the pointer is over.
    fn edge(&self) -> Option<Edge> {
        let (Some(side), (x, y)) = self.over? else { return None };
        let (width, height) = self.drawn.as_ref()?.size;
        let window = (width, height + HEIGHT);
        let (left, top) = side.place(window).0;
        edge_at((x + f64::from(left), y + f64::from(top)), window)
    }

    /// The shape of the pointer, when it is over the frame.
    pub fn shape(&self) -> Option<Shape> {
        self.over?;
        Some(self.edge().map_or(Shape::Of(organza::Cursor::Default), Shape::At))
    }

    /// Draws what is not as it should be. With `with_page` the page is drawn too, and all of it is shown at once.
    fn draw(
        &mut self,
        pictures: &mut Pictures,
        compositor: &Proxy,
        page: ((i32, i32), f64),
        asked: &Asked,
        with_page: bool,
    ) {
        let (size, scale) = page;
        let filled = asked.states.iter().any(|state| *state == MAXIMIZED || TILED.contains(state));
        let over = self.button().map(|button| (button, self.press.is_some_and(|press| press.on == Some(button))));
        let look = Look {
            width: size.0,
            scale,
            dark: settings::dark_appearance(),
            active: asked.is(ACTIVE),
            filled,
            maximized: asked.is(MAXIMIZED),
            // While a button is down no other lights up.
            over: over.filter(|over| self.press.is_none_or(|press| press.on == Some(over.0))),
        };
        let now = Drawn { size, look, is_shown: !asked.is(FULLSCREEN), buttons: settings::title_buttons() };
        let before = self.drawn.take();
        let same = |of: fn(&Drawn) -> (i32, i32, bool, bool, bool)| before.as_ref().map(of) == Some(of(&now));
        // Without the page nothing of another size is shown.
        let size_is_same = before.as_ref().is_some_and(|drawn| (drawn.size, drawn.look.scale) == (size, scale));
        if before.as_ref() == Some(&now) || !with_page && !size_is_same {
            self.drawn = before;
            return;
        }
        let mode = if with_page { p::subsurface::SET_SYNC } else { p::subsurface::SET_DESYNC };
        if self.title.as_ref().is_none_or(|title| title.scale != scale) {
            self.title = Some(Title::new(&self.text, scale));
        }
        if let Some(title) = &self.title {
            let pixels = now.is_shown.then(|| title_bar::bar(&now.look, &now.buttons, title));
            self.bar.sub.send(mode, &[]);
            self.bar.show(pictures, pixels.as_ref(), (size.0, HEIGHT), scale);
        }
        let shadow = |drawn: &Drawn| (drawn.size.0, drawn.size.1, drawn.look.active, drawn.look.filled, drawn.is_shown);
        if !same(shadow) {
            let window = (size.0, size.1 + HEIGHT);
            for (side, part) in &self.sides {
                let ((left, top), own) = side.place(window);
                let pixels = (now.is_shown && !filled).then(|| title_bar::shadow(*side, window, look.active));
                part.sub.send(mode, &[]);
                part.sub.send(p::subsurface::SET_POSITION, &[Arg::Int(left), Arg::Int(top - HEIGHT)]);
                // The pointer takes the edges of the window near it, and nothing farther.
                let region = compositor.make(p::compositor::CREATE_REGION, &[Arg::New]);
                let near = [-EDGE - left, -EDGE - top, window.0 + 2 * EDGE, window.1 + 2 * EDGE].map(Arg::Int);
                region.send(p::region::ADD, &near);
                part.surface.send(p::surface::SET_INPUT_REGION, &[Arg::Object(&region)]);
                region.end(p::region::DESTROY);
                part.show(pictures, pixels.as_ref(), own, 1.);
            }
        }
        self.drawn = Some(now);
    }

    /// The compositor draws the frame from now on, or the window goes.
    pub fn end(&self) {
        self.bar.end();
        self.sides.iter().for_each(|(_, part)| part.end());
    }
}

#[cfg(test)]
impl Frame {
    /// The surface of the shadow at a place around the window, and that place on it.
    pub(super) fn shadow_at(&self, (x, y): (i32, i32)) -> Option<(Id, (f64, f64))> {
        let (width, height) = self.drawn.as_ref()?.size;
        self.sides.iter().find_map(|(side, part)| {
            let ((left, top), size) = side.place((width, height + HEIGHT));
            let (x, y) = (x - left, y - top);
            let is_there = (0..size.0).contains(&x) && (0..size.1).contains(&y);
            is_there.then(|| (part.surface.id(), (x.into(), y.into())))
        })
    }
}

/// The edge of a window of this size, with its bar, that is nearest to a place around it.
fn edge_at((x, y): (f64, f64), (width, height): (i32, i32)) -> Option<Edge> {
    let (width, height) = (f64::from(width), f64::from(height));
    let (above, below) = (y < 0., y >= height);
    let (before, behind) = (x < 0., x >= width);
    if !(above || below || before || behind) {
        return None;
    }
    let (top, bottom) = (y < CORNER, y >= height - CORNER);
    let (left, right) = (x < CORNER, x >= width - CORNER);
    Some(match () {
        () if top && left => Edge::TopLeft,
        () if top && right => Edge::TopRight,
        () if bottom && left => Edge::BottomLeft,
        () if bottom && right => Edge::BottomRight,
        () if above => Edge::Top,
        () if below => Edge::Bottom,
        () if before => Edge::Left,
        () => Edge::Right,
    })
}

impl State {
    /// How high the bar is that the window draws itself.
    pub(super) fn bar_height(&self) -> i32 {
        if self.frame.is_some() && !self.asked.is(FULLSCREEN) { HEIGHT } else { 0 }
    }

    /// Draws what changed of the frame: with the next picture of the page, or at once.
    pub(super) fn draw_frame(&mut self, with_page: bool) {
        if let Some(frame) = &mut self.frame {
            let page = (self.size, self.scale);
            frame.draw(&mut self.pictures, &self.compositor, page, &self.asked, with_page);
        }
    }

    /// The pointer went to a place of the surface `id`, or away from all with `None`.
    pub(super) fn point_at_frame(&mut self, to: Option<(Id, (f64, f64))>) {
        let Some(frame) = &mut self.frame else { return };
        let shape = frame.shape();
        frame.over = to.and_then(|(id, place)| Some((frame.part(id)?, place)));
        if let (Some(Press { at, on: None }), Some((None, now))) = (frame.press, frame.over)
            && (now.0 - at.0).hypot(now.1 - at.1) > SLACK
        {
            (frame.press, frame.last) = (None, None);
            self.move_by_pointer();
        }
        let Some(frame) = &self.frame else { return };
        if frame.shape().is_some() && frame.shape() != shape {
            self.show_shape();
        }
    }

    /// A button of the pointer went down or up over the frame, at a time in milliseconds.
    pub(super) fn press_on_frame(&mut self, is_main: bool, is_down: bool, time: u32) {
        let Some(frame) = &mut self.frame else { return };
        let (button, edge) = (frame.button(), frame.edge());
        let Some((part, at)) = frame.over else { return };
        match (is_main, is_down) {
            (true, true) => {
                if let Some(edge) = edge {
                    return self.resize_by_pointer(edge);
                }
                if part.is_some() {
                    return;
                }
                frame.press = Some(Press { at, on: button });
                let is_second = |(first, place): (u32, (f64, f64))| {
                    time.wrapping_sub(first) <= DOUBLE && (at.0 - place.0).hypot(at.1 - place.1) <= SLACK
                };
                if button.is_some() {
                    frame.last = None;
                } else if frame.last.is_some_and(is_second) {
                    (frame.press, frame.last) = (None, None);
                    self.toggle_maximize();
                } else {
                    frame.last = Some((time, at));
                }
            }
            (true, false) => {
                let pressed = frame.press.take().and_then(|press| press.on);
                match pressed.filter(|_| pressed == button) {
                    Some(Button::Close) => self.events.push_back(Event::Close),
                    Some(Button::Maximize) => self.toggle_maximize(),
                    Some(Button::Minimize) => self.toplevel.send(p::toplevel::SET_MINIMIZED, &[]),
                    None => {}
                }
            }
            (false, true) if part.is_none() && button.is_none() => {
                if let Some(seat) = &self.seat {
                    let place = [at.0, at.1].map(|side| Arg::Int(side as i32));
                    let args = [Arg::Object(seat.proxy()), Arg::Uint(seat.pressed()), place[0], place[1]];
                    self.toplevel.send(p::toplevel::SHOW_WINDOW_MENU, &args);
                }
            }
            (false, _) => {}
        }
    }

    pub(super) fn move_by_pointer(&self) {
        if let Some(seat) = &self.seat {
            self.toplevel.send(p::toplevel::MOVE, &[Arg::Object(seat.proxy()), Arg::Uint(seat.pressed())]);
        }
    }

    pub(super) fn resize_by_pointer(&self, edge: Edge) {
        if let Some(seat) = &self.seat {
            let args = [Arg::Object(seat.proxy()), Arg::Uint(seat.pressed()), Arg::Uint(number_of(edge))];
            self.toplevel.send(p::toplevel::RESIZE, &args);
        }
    }

    pub(super) fn toggle_maximize(&self) {
        let is_large = self.asked.is(MAXIMIZED);
        self.toplevel.send(if is_large { p::toplevel::UNSET_MAXIMIZED } else { p::toplevel::SET_MAXIMIZED }, &[]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_places_around_a_window_are_its_edges() {
        let at = |x, y| edge_at((x, y), (400, 300));
        assert_eq!(
            [at(200., -1.), at(200., 301.), at(-1., 150.), at(400., 150.)],
            [Some(Edge::Top), Some(Edge::Bottom), Some(Edge::Left), Some(Edge::Right)]
        );
        assert_eq!(
            [at(-3., 10.), at(395., -3.), at(5., 304.), at(402., 299.)],
            [Some(Edge::TopLeft), Some(Edge::TopRight), Some(Edge::BottomLeft), Some(Edge::BottomRight)]
        );
        assert_eq!(at(200., 150.), None);
    }
}
