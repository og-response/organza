//! Small pictures side by side, and the viewer that they open: a picture grows out of its place until it fills the
//! window, zooms under the pointer, and gives way to the next one.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use organza::style::{Dimension, LengthPercentageAuto, Style};
use organza::{
    Canvas, Color, Corners, Cursor, DragEvent, DragPhase, El, FONT_SEMIBOLD, Fit, Handler, ImageFill, ImageId, Key,
    Lasting, Local, NodeId, Overlay, Point, Rect, Role, Slot, Ui, canvas, div, img, point, rgb, text,
};

use crate::Theme;
use crate::effects::follow::{Moves, Spring, run};
use crate::effects::is_shown;
use crate::glance::on_size;
use crate::outline::move_focus;
use crate::shortcut::cross;
use crate::value::Given;

/// The room from one small picture to the next.
const GAP: f32 = 8.;
/// The room that the viewer leaves over a picture for its buttons, under it without words and with them, and beside it.
const ABOVE: f32 = 60.;
const BELOW: f32 = 24.;
const WORDS: f32 = 84.;
const BESIDE: f32 = 20.;
/// The room from one large picture to the next, while they pass.
const BETWEEN: f32 = 32.;
/// What is behind a large picture.
const NIGHT: Color = rgb(0x0a0a0c);
/// How fast a picture goes to its place, in radians a second.
const QUICK: f32 = 17.;
/// How far the pointer moves before a press is a drag, and before a drag turns to the next picture or closes the viewer.
const SLOP: f32 = 5.;
const TURNS: f32 = 60.;
const CLOSES: f32 = 90.;
/// What a double press zooms to, one press of a button by how much, and an arrow key how far it moves.
const CLOSER: f32 = 2.5;
const STEP: f32 = 1.5;
const NUDGE: f32 = 80.;
/// The least and the most that a picture can be zoomed, where the second is a share of its own size.
const MOST: f32 = 4.;
/// The size of small text as a share of the text size.
const SMALL: f32 = 0.93;

/// A picture for [`Theme::picture_grid`] and [`Theme::open_pictures`].
#[derive(Clone, Debug)]
pub struct Picture {
    image: ImageId,
    small: Option<ImageId>,
    name: String,
    words: String,
    at: Option<Slot>,
}

impl Picture {
    /// The picture `image`, which [`Ui::add_image`] has given. `name` is what stands under it and what a screen reader
    /// says, such as "Harbour at dawn".
    pub fn new(image: ImageId, name: impl Into<String>) -> Picture {
        Picture { image, small: None, name: name.into(), words: String::new(), at: None }
    }

    /// A second line under the name, such as where and when it was taken.
    pub fn words(mut self, words: impl Into<String>) -> Picture {
        self.words = words.into();
        self
    }

    /// The image to show in the grid, for a picture that is too large to be drawn small.
    pub fn small(mut self, image: ImageId) -> Picture {
        self.small = Some(image);
        self
    }

    /// The element that shows the picture on the page. The viewer has it grow out of there, and go back into it. A
    /// [`Theme::picture_grid`] sets this itself.
    pub fn at(mut self, slot: &Slot) -> Picture {
        self.at = Some(slot.clone());
        self
    }
}

/// How the pictures of a [`Theme::picture_grid`] lie, and the words of its viewer, to be said in the language of the app.
#[derive(Clone, Debug, PartialEq)]
pub struct PictureOptions {
    /// The least width and height of a small picture. They are as much wider as it takes to fill the row.
    pub side: f32,
    /// The word in "3 of 12".
    pub of: String,
    /// What a screen reader says of the buttons.
    pub close: String,
    /// The button to the next picture.
    pub next: String,
    /// The button to the picture before.
    pub back: String,
    /// The button that zooms in.
    pub closer: String,
    /// The button that zooms out.
    pub farther: String,
    /// The button that shows the whole picture again.
    pub whole: String,
}

impl Default for PictureOptions {
    fn default() -> Self {
        PictureOptions {
            side: 132.,
            of: "of".into(),
            close: "Close".into(),
            next: "Next picture".into(),
            back: "Previous picture".into(),
            closer: "Zoom in".into(),
            farther: "Zoom out".into(),
            whole: "Whole picture".into(),
        }
    }
}

/// The small pictures.
struct Grid {
    theme: Given<Theme>,
    options: Given<PictureOptions>,
    pictures: RefCell<Vec<Picture>>,
    wide: Cell<f32>,
}

impl Grid {
    /// Makes the pictures as wide as it takes to fill their rows.
    fn fit(&self, ui: &mut Ui) {
        let side = tile(self.wide.get(), self.options.get().side);
        for id in self.pictures.borrow().iter().filter_map(|p| p.at.as_ref()?.get()) {
            ui.set_style(id, |s| {
                (s.size.width, s.size.height) = (Dimension::Length(side), Dimension::Length(side));
            });
        }
    }

    fn open(&self, ui: &mut Ui, at: usize) {
        let pictures = self.pictures.borrow().clone();
        self.theme.get().open_pictures(ui, pictures, at, &self.options.get());
    }
}

/// The side of the pictures that fill a row of this width, each at least `side` wide.
fn tile(wide: f32, side: f32) -> f32 {
    let side = side.max(1.);
    let count = ((wide + GAP) / (side + GAP)).floor().max(1.);
    // A little less, so that no rounding sends the last one to the next row.
    if wide > 0. { ((wide - GAP * (count - 1.)) / count - 0.01).max(1.) } else { side }
}

/// The rectangle on the way from `a` to `b`.
fn between(a: Rect, b: Rect, t: f32) -> Rect {
    let on = |a: f32, b: f32| a + (b - a) * t;
    Rect::new(on(a.x, b.x), on(a.y, b.y), on(a.w, b.w), on(a.h, b.h))
}

impl Lasting for Grid {
    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.theme.take(&next.theme);
        self.options.take(&next.options);
        self.pictures.swap(&next.pictures);
        self.fit(ui);
    }
}

/// What is seen in the viewer.
#[derive(Clone, Copy)]
struct Look {
    /// How far the viewer has opened, from 0 to 1.
    seen: Spring,
    /// The picture in the middle. Between two pictures both are on the way.
    at: Spring,
    /// How many times larger than the whole picture it is, and how far it is from its place.
    zoom: Spring,
    x: Spring,
    y: Spring,
}

impl Look {
    fn springs(&mut self) -> [&mut Spring; 5] {
        let Look { seen, at, zoom, x, y } = self;
        [seen, at, zoom, x, y]
    }

    fn is_zoomed(&self) -> bool {
        self.zoom.aim > 1.001
    }
}

/// What a drag does. It is known once the pointer has gone some way.
#[derive(Clone, Copy, PartialEq)]
enum Way {
    /// To the next picture or to the one before.
    Along,
    /// Down or up and out of the viewer.
    Out,
    /// Over a picture that is larger than the window.
    Over,
}

#[derive(Clone, Copy)]
struct Drag {
    from: Point,
    /// Where the picture and the row of pictures were when its way was found.
    was: (f32, f32, f32),
    way: Option<Way>,
}

struct Viewer {
    options: PictureOptions,
    pictures: Vec<Picture>,
    index: Cell<usize>,
    /// The picture that `zoom`, `x` and `y` are of: the last one until it is out of sight.
    held: Cell<usize>,
    look: Cell<Look>,
    drag: Cell<Option<Drag>>,
    /// Whether the last press became a drag.
    was_pulled: Cell<bool>,
    root: Slot,
    night: Slot,
    /// Two nodes are enough: of two pictures that are seen at once, one has an even place and the other an odd one.
    shown: [Slot; 2],
    laid: [Cell<Rect>; 2],
    /// The buttons and the words around it.
    bars: [Slot; 4],
    name: Slot,
    words: Slot,
    count: Slot,
    percent: Slot,
    close: Slot,
    back: Slot,
    next: Slot,
    closer: Slot,
    farther: Slot,
    moves: Moves,
    is_over: Cell<bool>,
    me: Weak<Viewer>,
}

impl Viewer {
    /// Where the whole picture `at` lies in the window: in the middle of the room between the bars, and no larger than
    /// it is itself.
    fn whole(&self, ui: &Ui, at: usize) -> Rect {
        let (view, picture) = (ui.viewport(), &self.pictures[at]);
        let below = if picture.name.is_empty() && picture.words.is_empty() { BELOW } else { WORDS };
        let (w, h) = ui.image(picture.image).map_or((0., 0.), |i| (i.width as f32, i.height as f32));
        let (wide, high) = ((view.w - 2. * BESIDE).max(1.), (view.h - ABOVE - below).max(1.));
        let scale = (wide / w.max(1.)).min(high / h.max(1.)).min(1.);
        let (w, h) = (w * scale, h * scale);
        Rect::new((view.w - w) / 2., ABOVE + (high - h) / 2., w, h)
    }

    /// The most that the picture can be zoomed.
    fn most(&self, ui: &Ui, at: usize) -> f32 {
        let own = ui.image(self.pictures[at].image).map_or(1., |i| i.width as f32);
        (MOST * own / self.whole(ui, at).w.max(1.)).max(MOST)
    }

    /// How far the picture may be from its place when it is `zoom` times as large, so that no edge of it comes in.
    fn reach(&self, ui: &Ui, zoom: f32) -> (f32, f32) {
        let (view, whole) = (ui.viewport(), self.whole(ui, self.index.get()));
        let beyond = |long: f32, room: f32| ((long * zoom - room) / 2.).max(0.);
        (beyond(whole.w, view.w - 2. * BESIDE), beyond(whole.h, view.h - ABOVE - BELOW))
    }

    /// The place on the page out of which the picture grows, and how round its corners are there.
    fn origin(&self, ui: &Ui, at: usize) -> Option<(Rect, f32)> {
        let id = self.pictures[at].at.as_ref()?.get().filter(|&id| ui.is_live(id) && is_shown(ui, id))?;
        let part = ui.drawn_bounds(id).filter(|part| part.w > 0. && part.h > 0.)?;
        Some((part, ui.paint(id).map_or(0., |p| p.radius.tl)))
    }

    fn start(&self, ui: &mut Ui) {
        if let (Some(root), Some(me)) = (self.root.get(), self.me.upgrade()) {
            run(ui, root, &self.moves, move |ui, _, secs| me.step(ui, secs));
        }
    }

    fn step(&self, ui: &mut Ui, secs: Option<f32>) -> bool {
        let mut look = self.look.get();
        let mut rests = true;
        let is_held = self.drag.get().is_some_and(|drag| drag.way.is_some());
        for (i, spring) in look.springs().into_iter().enumerate() {
            match secs {
                // What the pointer holds stays under it.
                Some(_) if is_held && i > 0 => continue,
                Some(secs) => spring.step(secs, QUICK, 1.),
                None => spring.jump(),
            }
            rests &= spring.rests([0.002, 0.0005, 0.0005, 0.1, 0.1][i]);
        }
        self.look.set(look);
        if rests && self.is_over.get() {
            self.root.get().into_iter().for_each(|root| ui.close_overlay(root));
            return false;
        }
        self.lay(ui);
        !rests
    }

    /// Puts everything where it is now.
    fn lay(&self, ui: &mut Ui) {
        let (look, view) = (self.look.get(), ui.viewport());
        let seen = look.seen.now.clamp(0., 1.);
        // A picture that is pulled out of the viewer lets the page through.
        let pulled = if look.is_zoomed() { 0. } else { (look.y.now.abs() / (view.h * 0.8)).min(0.5) };
        self.night.get().into_iter().for_each(|id| ui.set_opacity(id, seen * (1. - pulled)));
        let bars = (seen * 2. - 1.).max(0.) * (1. - 2. * pulled);
        // Words are hard to read over a picture that has grown under them.
        let clear = if self.held.get() == self.index.get() { 1. - (look.zoom.now - 1.) * 6. } else { 1. };
        for (i, id) in self.bars.iter().enumerate().filter_map(|(i, bar)| Some((i, bar.get()?))) {
            ui.set_opacity(id, if i == 3 { bars * clear.clamp(0., 1.) } else { bars });
        }
        let first = look.at.now.floor() as isize;
        for (side, slot) in self.shown.iter().enumerate() {
            let Some(id) = slot.get() else { continue };
            let at = if first.rem_euclid(2) == side as isize { first } else { first + 1 };
            let away = (at as f32 - look.at.now) * (view.w + BETWEEN);
            let at = usize::try_from(at).ok().filter(|&at| at < self.pictures.len() && away.abs() < view.w);
            let Some(at) = at else {
                ui.set_opacity(id, 0.);
                continue;
            };
            self.lay_picture(ui, (id, &self.laid[side]), at, away);
        }
    }

    fn lay_picture(&self, ui: &mut Ui, (id, laid): (NodeId, &Cell<Rect>), at: usize, away: f32) {
        let look = self.look.get();
        let seen = look.seen.now;
        let whole = self.whole(ui, at);
        let origin = if seen < 1. && at == self.index.get() { Some(self.origin(ui, at)) } else { None };
        let (rect, round, opacity, scale) = match origin {
            Some(Some((small, round))) => (between(small, whole, seen), round * (1. - seen).max(0.), 1., 1.),
            // With no place on the page it comes from nowhere.
            Some(None) => (whole, 0., seen.clamp(0., 1.), 0.94 + 0.06 * seen),
            None => (whole, 0., 1., 1.),
        };
        if laid.replace(rect) != rect {
            ui.set_style(id, |s| {
                (s.inset.left, s.inset.top) =
                    (LengthPercentageAuto::Length(rect.x), LengthPercentageAuto::Length(rect.y));
                (s.size.width, s.size.height) = (Dimension::Length(rect.w.max(0.)), Dimension::Length(rect.h.max(0.)));
            });
        }
        let is_held = at == self.held.get();
        let (zoom, x, y) = if is_held { (look.zoom.now, look.x.now, look.y.now) } else { (1., 0., 0.) };
        let small = if is_held && !look.is_zoomed() { 1. - 0.3 * (y.abs() / ui.viewport().h).min(1.) } else { 1. };
        let fill = ImageFill { id: self.pictures[at].image, fit: Fit::Cover, hole: None };
        ui.set_paint(id, |p| {
            p.image = Some(fill);
            p.opacity = opacity;
            p.radius = Corners::all(round);
            p.transform.scale = zoom * small * scale;
            p.transform.translate = point(x + away, y);
        });
    }

    /// Says which picture it is, and turns off the buttons that have nothing to do.
    fn say(&self, ui: &mut Ui) {
        let (at, last) = (self.index.get(), self.pictures.len() - 1);
        let picture = &self.pictures[at];
        let count = format!("{} {} {}", at + 1, self.options.of, last + 1);
        for (slot, words) in [(&self.name, &picture.name), (&self.words, &picture.words), (&self.count, &count)] {
            slot.get().into_iter().for_each(|id| ui.set_text(id, words));
        }
        if let Some(root) = self.root.get() {
            let words = [picture.name.as_str(), picture.words.as_str(), if last > 0 { count.as_str() } else { "" }];
            let words: Vec<_> = words.into_iter().filter(|words| !words.is_empty()).collect();
            ui.set_access(root, |a| a.label = Some(words.join(", ")));
        }
        self.turn_off(ui, &self.back, at == 0);
        self.turn_off(ui, &self.next, at == last);
        self.say_zoom(ui);
    }

    fn say_zoom(&self, ui: &mut Ui) {
        let (at, zoom) = (self.index.get(), self.zoom());
        let own = ui.image(self.pictures[at].image).map_or(1., |i| i.width as f32);
        let share = (self.whole(ui, at).w * zoom / own.max(1.) * 100.).round();
        self.percent.get().into_iter().for_each(|id| ui.set_text(id, &format!("{share}%")));
        self.turn_off(ui, &self.farther, zoom <= 1.001);
        self.turn_off(ui, &self.closer, zoom >= self.most(ui, at) - 0.001);
    }

    /// The focus of a button that is turned off goes to the one that closes the viewer.
    fn turn_off(&self, ui: &mut Ui, button: &Slot, off: bool) {
        let Some(id) = button.get() else { return };
        if off && ui.focused() == Some(id) {
            self.close.get().into_iter().for_each(|close| move_focus(ui, close));
        }
        ui.set_disabled(id, off);
    }

    /// How large the picture in the middle is, or gets.
    fn zoom(&self) -> f32 {
        if self.held.get() == self.index.get() { self.look.get().zoom.aim } else { 1. }
    }

    fn go(&self, ui: &mut Ui, to: usize) {
        if to >= self.pictures.len() || self.is_over.get() {
            return;
        }
        let from = self.index.replace(to);
        let mut look = self.look.get();
        look.at.aim = to as f32;
        // Past what is between them they do not fly.
        look.at.now = look.at.now.clamp(look.at.aim - 1., look.at.aim + 1.);
        (look.zoom.aim, look.x.aim, look.y.aim) = (1., 0., 0.);
        self.look.set(look);
        if from != to {
            // The page behind follows, so that the picture finds its place there when the viewer closes.
            if let Some(id) = self.pictures[to].at.as_ref().and_then(Slot::get).filter(|&id| ui.is_live(id)) {
                ui.reveal(id);
            }
            self.say(ui);
        }
        self.start(ui);
    }

    fn turn(&self, ui: &mut Ui, by: isize) {
        if let Some(to) = self.index.get().checked_add_signed(by) {
            self.go(ui, to);
        }
    }

    /// Zooms to `zoom`. What is at `p` in the window stays there.
    fn zoom_to(&self, ui: &mut Ui, zoom: f32, p: Point) {
        if self.is_over.get() {
            return;
        }
        let at = self.index.get();
        let mut look = self.look.get();
        if self.held.replace(at) != at {
            (look.zoom, look.x, look.y) = (Spring::at(1.), Spring::at(0.), Spring::at(0.));
        }
        let zoom = zoom.clamp(1., self.most(ui, at));
        let middle = self.whole(ui, at).center();
        let (reach, grows) = (self.reach(ui, zoom), zoom / look.zoom.aim);
        let stays = |p: f32, middle: f32, off: f32, reach: f32| {
            let away = p - middle;
            (away - (away - off) * grows).clamp(-reach, reach)
        };
        look.x.aim = stays(p.x, middle.x, look.x.aim, reach.0);
        look.y.aim = stays(p.y, middle.y, look.y.aim, reach.1);
        look.zoom.aim = zoom;
        self.look.set(look);
        self.say_zoom(ui);
        self.start(ui);
    }

    /// Zooms by `by` around the middle of the window.
    fn zoom_by(&self, ui: &mut Ui, by: f32) {
        let middle = self.whole(ui, self.index.get()).center();
        self.zoom_to(ui, self.zoom() * by, middle);
    }

    /// Zooms a whole picture in around `p`, and shows one that is zoomed in whole again.
    fn zoom_or_not(&self, ui: &mut Ui, p: Point) {
        let own = ui.image(self.pictures[self.index.get()].image).map_or(1., |i| i.width as f32);
        // To its own size, where that is much larger.
        let closer = (own / self.whole(ui, self.index.get()).w.max(1.)).max(CLOSER);
        self.zoom_to(ui, if self.zoom() > 1.001 { 1. } else { closer }, p);
    }

    /// Moves a picture that is larger than the window. Returns whether it is one.
    fn nudge(&self, ui: &mut Ui, x: f32, y: f32) -> bool {
        let mut look = self.look.get();
        if self.zoom() <= 1.001 {
            return false;
        }
        let reach = self.reach(ui, look.zoom.aim);
        look.x.aim = (look.x.aim + x).clamp(-reach.0, reach.0);
        look.y.aim = (look.y.aim + y).clamp(-reach.1, reach.1);
        self.look.set(look);
        self.start(ui);
        true
    }

    fn key(&self, ui: &mut Ui, key: &Key) -> bool {
        if key.control || key.command || key.option {
            return false;
        }
        match key.name.as_str() {
            "left" => _ = self.nudge(ui, NUDGE, 0.) || self.turns(ui, -1),
            "right" => _ = self.nudge(ui, -NUDGE, 0.) || self.turns(ui, 1),
            "up" => _ = self.nudge(ui, 0., NUDGE),
            "down" => _ = self.nudge(ui, 0., -NUDGE),
            "pageup" => self.turn(ui, -1),
            "pagedown" => self.turn(ui, 1),
            "home" => self.go(ui, 0),
            "end" => self.go(ui, self.pictures.len() - 1),
            "+" | "=" => self.zoom_by(ui, STEP),
            "-" | "_" => self.zoom_by(ui, 1. / STEP),
            "0" => self.zoom_by(ui, 0.),
            _ => return false,
        }
        true
    }

    fn turns(&self, ui: &mut Ui, by: isize) -> bool {
        self.turn(ui, by);
        true
    }

    fn dragged(&self, ui: &mut Ui, e: DragEvent) {
        let look = self.look.get();
        match e.phase {
            DragPhase::Start => {
                self.drag.set(Some(Drag { from: e.pos, was: (0., 0., 0.), way: None }));
            }
            DragPhase::Move => {
                let Some(mut drag) = self.drag.get().filter(|_| !self.is_over.get()) else { return };
                let (x, y) = (e.pos.x - drag.from.x, e.pos.y - drag.from.y);
                if drag.way.is_none() {
                    if x.hypot(y) < SLOP {
                        return;
                    }
                    // It may have glided on since the press.
                    drag.was = (look.x.now, look.y.now, look.at.now);
                    let along = x.abs() > y.abs() && self.pictures.len() > 1;
                    drag.way = Some(match along {
                        _ if self.zoom() > 1.001 => Way::Over,
                        true => Way::Along,
                        false => Way::Out,
                    });
                    self.was_pulled.set(true);
                    if drag.way != Some(Way::Along) {
                        self.held.set(self.index.get());
                    }
                    self.drag.set(Some(drag));
                }
                self.follow(ui, &drag, x, y);
            }
            DragPhase::End => {
                let Some(drag) = self.drag.take() else { return };
                self.let_go(ui, &drag, e.pos);
            }
        }
    }

    /// Has the picture follow the pointer, which has gone so far.
    fn follow(&self, ui: &mut Ui, drag: &Drag, x: f32, y: f32) {
        let mut look = self.look.get();
        // Past the end it follows less.
        let soft = |v: f32, least: f32, most: f32| v.clamp(least, most) + (v - v.clamp(least, most)) * 0.35;
        match drag.way {
            Some(Way::Over) => {
                let reach = self.reach(ui, look.zoom.now);
                look.x = Spring::from(soft(drag.was.0 + x, -reach.0, reach.0), look.x.aim);
                look.y = Spring::from(soft(drag.was.1 + y, -reach.1, reach.1), look.y.aim);
            }
            Some(Way::Along) => {
                let last = self.pictures.len() as f32 - 1.;
                let at = drag.was.2 - x / (ui.viewport().w + BETWEEN);
                look.at = Spring::from(soft(at, 0., last), look.at.aim);
            }
            _ => {
                look.x = Spring::from(drag.was.0 + x * 0.6, 0.);
                look.y = Spring::from(drag.was.1 + y, 0.);
            }
        }
        self.look.set(look);
        self.lay(ui);
        ui.request_frame();
    }

    fn let_go(&self, ui: &mut Ui, drag: &Drag, pos: Point) {
        let (x, y) = (pos.x - drag.from.x, pos.y - drag.from.y);
        match drag.way {
            None => {
                // A press beside the picture.
                let side = self.index.get() % 2;
                let picture = self.shown[side].get().and_then(|id| ui.drawn_bounds(id));
                if picture.is_none_or(|picture| !picture.contains(pos)) {
                    self.end(ui);
                }
            }
            Some(Way::Over) => {
                let mut look = self.look.get();
                let reach = self.reach(ui, look.zoom.aim);
                look.x.aim = look.x.now.clamp(-reach.0, reach.0);
                look.y.aim = look.y.now.clamp(-reach.1, reach.1);
                self.look.set(look);
                self.start(ui);
            }
            Some(Way::Along) if x.abs() > TURNS => self.turn(ui, if x < 0. { 1 } else { -1 }),
            Some(Way::Out) if y.abs() > CLOSES => self.end(ui),
            Some(_) => {}
        }
        self.start(ui);
    }

    /// Closes the viewer: the picture goes back to its place on the page.
    fn end(&self, ui: &mut Ui) {
        if self.is_over.replace(true) {
            return;
        }
        let mut look = self.look.get();
        (look.seen.aim, look.zoom.aim, look.x.aim, look.y.aim) = (0., 1., 0., 0.);
        self.look.set(look);
        self.start(ui);
    }
}

impl Theme {
    /// Small pictures side by side, in rows as wide as the grid. Each is a button that opens the viewer of
    /// [`Theme::open_pictures`] with that picture, and takes it back when that closes.
    ///
    /// ```
    /// use organza::{El, ImageId};
    /// use organza_widgets::{Picture, PictureOptions, Theme};
    ///
    /// fn album(theme: &Theme, dawn: ImageId, market: ImageId) -> El {
    ///     let pictures = [
    ///         Picture::new(dawn, "Harbour at dawn").words("Lisbon, 6 in the morning"),
    ///         Picture::new(market, "Fish market"),
    ///     ];
    ///     theme.picture_grid(pictures, &PictureOptions::default())
    /// }
    /// ```
    pub fn picture_grid(&self, pictures: impl IntoIterator<Item = Picture>, options: &PictureOptions) -> El {
        let pictures: Vec<_> = pictures.into_iter().map(|p| p.at(&Slot::default())).collect();
        let grid = Rc::new(Grid {
            theme: Given::new(self.clone()),
            options: Given::new(options.clone()),
            pictures: RefCell::new(pictures.clone()),
            wide: Cell::new(0.),
        });
        let (local, sized) = (Local::of(&grid), Rc::downgrade(&grid));
        let fits = on_size(move |ui, size| {
            if let Some(grid) = sized.upgrade()
                && grid.wide.replace(size.w) != size.w
            {
                grid.fit(ui);
            }
        });
        let mut same = HashMap::new();
        let tiles = pictures.iter().enumerate().map(|(at, picture)| {
            let nth = same.entry(picture.image).and_modify(|nth| *nth += 1).or_insert(0);
            let small = img(picture.small.unwrap_or(picture.image)).object_fit(Fit::Cover);
            let opens = local.clone();
            small
                .key((picture.image, *nth))
                .slot(picture.at.as_ref().expect("the grid has given it one"))
                .role(Role::Button)
                .access_label(picture.name.as_str())
                .focusable()
                .cursor(Cursor::Pointer)
                .flex_shrink_0()
                .size(options.side)
                .rounded(self.radius)
                .hover_scale(1.03)
                .active_scale(0.98)
                .transition(std::time::Duration::from_millis(140))
                .focus_ring(self.focus, 2., 2.)
                .on_click(move |ui, _| opens.get().open(ui, at))
        });
        div().local(&local).w_full().flex_row().flex_wrap().gap(GAP).child(fits).children(tiles.collect::<Vec<_>>())
    }

    /// Opens a viewer of `pictures` over the page with the one at `at`, and returns that overlay. The picture grows out
    /// of its place on the page, which [`Picture::at`] says, and goes back into it when the viewer closes.
    ///
    /// The wheel zooms at the pointer, and a double press zooms in and out. A drag moves a picture that is zoomed in, and
    /// turns one that is not to the next, or closes the viewer when it goes up or down. The arrow keys turn to the next
    /// picture too, or move one that is zoomed in, Home and End go to the first and the last, `+`, `-` and `0` zoom, and
    /// Escape closes the viewer, as a press beside the picture does. Without a picture nothing opens.
    ///
    /// ```
    /// use organza::text::FakeText;
    /// use organza::{Image, Slot, Ui, div, img, size};
    /// use organza_widgets::{Picture, PictureOptions, Theme};
    ///
    /// let mut ui = Ui::new(Box::new(FakeText::default()), size(600., 400.), 1., div());
    /// let dawn = ui.add_image(Image::new(2, 1, vec![255; 8]).unwrap());
    /// let slot = Slot::default();
    /// ui.append(ui.root(), img(dawn).slot(&slot).w(120.).h(80.));
    /// let pictures = [Picture::new(dawn, "Harbour at dawn").at(&slot)];
    /// Theme::light().open_pictures(&mut ui, pictures, 0, &PictureOptions::default());
    /// ```
    pub fn open_pictures(
        &self,
        ui: &mut Ui,
        pictures: impl IntoIterator<Item = Picture>,
        at: usize,
        options: &PictureOptions,
    ) -> Option<NodeId> {
        let pictures: Vec<Picture> = pictures.into_iter().collect();
        let at = at.min(pictures.len().checked_sub(1)?);
        let look = Look {
            seen: Spring::from(0., 1.),
            at: Spring::at(at as f32),
            zoom: Spring::at(1.),
            x: Spring::at(0.),
            y: Spring::at(0.),
        };
        let viewer = Rc::new_cyclic(|me| Viewer {
            options: options.clone(),
            pictures,
            index: Cell::new(at),
            held: Cell::new(at),
            look: Cell::new(look),
            drag: Cell::new(None),
            was_pulled: Cell::new(false),
            root: Slot::default(),
            night: Slot::default(),
            shown: Default::default(),
            laid: Default::default(),
            bars: Default::default(),
            name: Slot::default(),
            words: Slot::default(),
            count: Slot::default(),
            percent: Slot::default(),
            close: Slot::default(),
            back: Slot::default(),
            next: Slot::default(),
            closer: Slot::default(),
            farther: Slot::default(),
            moves: Moves::default(),
            is_over: Cell::new(false),
            me: me.clone(),
        });
        let (keys, turned, sized, ended) = (viewer.clone(), viewer.clone(), viewer.clone(), viewer.clone());
        let night = div().slot(&viewer.night).absolute().left(0.).top(0.).size_full().bg(NIGHT).opacity(0.);
        let root = div()
            .slot(&viewer.root)
            .role(Role::Dialog)
            // A press on a picture leaves the keys to the viewer.
            .focusable()
            .tab_index(-1)
            .size_full()
            .overflow_hidden()
            .on_key(move |ui, _, key| keys.key(ui, key))
            .on_wheel(move |ui, _, delta| {
                let at = ui.pointer().unwrap_or_default();
                turned.zoom_to(ui, turned.zoom() * (-delta.y * 0.0025).clamp(-0.7, 0.7).exp(), at);
                true
            })
            .child(night)
            .child(viewer_stage(&viewer))
            .children(self.viewer_bars(&viewer))
            // A window of another size has everything at another place.
            .child(on_size(move |ui, _| {
                sized.say_zoom(ui);
                sized.lay(ui);
            }));
        let on_dismiss: Handler = Box::new(move |ui: &mut Ui, _| ended.end(ui));
        let id = ui.open_overlay(root, Overlay { modal: true, on_dismiss: Some(on_dismiss), ..Default::default() });
        viewer.say(ui);
        viewer.close.get().into_iter().for_each(|close| move_focus(ui, close));
        viewer.lay(ui);
        viewer.start(ui);
        Some(id)
    }

    /// The buttons and the words around the picture, which are light on dark in every theme.
    fn viewer_bars(&self, viewer: &Rc<Viewer>) -> [El; 4] {
        let ink = Color::WHITE;
        let on_night = Theme { text: ink, focus: ink, ..self.clone() };
        let (rest, hover, pressed) = (rgb(0x1c1c20).opacity(0.72), rgb(0x3a3a40), rgb(0x4a4a52));
        let button = |slot: &Slot, name: &str, act: fn(&Viewer, &mut Ui)| {
            let viewer = viewer.clone();
            let button = on_night.pressable(rest, hover, pressed, Color::TRANSPARENT).rounded_full();
            button.slot(slot).access_label(name).flex_shrink_0().size(40.).on_click(move |ui, _| act(&viewer, ui))
        };
        let mark = |paint: fn(&mut Canvas)| canvas(paint).size(14.);
        let options = &viewer.options;
        let is_alone = viewer.pictures.len() == 1;
        let close = button(&viewer.close, &options.close, |v, ui| v.end(ui)).child(cross(ink));
        let whole = on_night.pressable(rest, hover, pressed, Color::TRANSPARENT).rounded_full();
        let resets = viewer.clone();
        let whole = whole
            .access_label(options.whole.as_str())
            .h(40.)
            .min_w(64.)
            .on_click(move |ui, _| resets.zoom_by(ui, 0.))
            .child(text("").slot(&viewer.percent).text_size(self.text_size * SMALL).text_color(ink));
        let zoom = div()
            .flex_row()
            .gap(6.)
            .pr(54.)
            .child(button(&viewer.farther, &options.farther, |v, ui| v.zoom_by(ui, 1. / STEP)).child(mark(minus)))
            .child(whole)
            .child(button(&viewer.closer, &options.closer, |v, ui| v.zoom_by(ui, STEP)).child(mark(plus)));
        let count = text("").slot(&viewer.count).text_size(self.text_size * SMALL).text_color(ink.opacity(0.75));
        // The first stop of the Tab key is the one that closes, though it is drawn last.
        let above = div()
            .slot(&viewer.bars[0])
            .absolute()
            .right(12.)
            .top(10.)
            .opacity(0.)
            .child(close.absolute().right(0.).top(0.))
            .child(zoom);
        // Each lies on the pictures alone, so that what is between them takes the drags.
        let beside = |bar: usize, slot: &Slot, name: &str, act: fn(&Viewer, &mut Ui), paint: fn(&mut Canvas)| {
            let button = button(slot, name, act).child(mark(paint)).when(is_alone, El::hidden);
            let middle = |s: &mut Style| s.inset.top = LengthPercentageAuto::Percent(0.5);
            div().slot(&viewer.bars[bar]).absolute().style(middle).opacity(0.).child(button.translate(0., -20.))
        };
        let back = beside(1, &viewer.back, &options.back, |v, ui| v.turn(ui, -1), to_left).left(12.);
        let next = beside(2, &viewer.next, &options.next, |v, ui| v.turn(ui, 1), to_right).right(12.);
        let words = |slot: &Slot, size: f32, ink: Color| text("").slot(slot).text_size(size).text_color(ink);
        let below = div()
            .slot(&viewer.bars[3])
            .ignore_pointer()
            .absolute()
            .left(0.)
            .top(0.)
            .size_full()
            .opacity(0.)
            .child(div().absolute().left(20.).top(20.).child(count).when(is_alone, El::hidden))
            .child(
                div()
                    .absolute()
                    .left(BESIDE)
                    .right(BESIDE)
                    .bottom(18.)
                    .flex_col()
                    .items_center()
                    .gap(2.)
                    .child(words(&viewer.name, self.text_size, ink).font_weight(FONT_SEMIBOLD))
                    .child(words(&viewer.words, self.text_size * SMALL, ink.opacity(0.72))),
            );
        [above, back, next, below]
    }
}

/// Where the pictures are, and what takes the presses and drags on them.
fn viewer_stage(viewer: &Rc<Viewer>) -> El {
    let (dragged, pressed) = (viewer.clone(), viewer.clone());
    let picture = |side: usize| {
        div().slot(&viewer.shown[side]).absolute().left(0.).top(0.).size(0.).opacity(0.).access_hidden().layer()
    };
    div()
        .absolute()
        .left(0.)
        .top(0.)
        .size_full()
        .child(picture(0))
        .child(picture(1))
        .on_drag(move |ui, _, e| dragged.dragged(ui, e))
        .on_press(move |ui, _, e| {
            // Two quick drags are no double press.
            let was_pulled = pressed.was_pulled.take();
            if e.count == 2 && !was_pulled && !pressed.is_over.get() {
                pressed.zoom_or_not(ui, e.pos);
            }
            false
        })
}

fn minus(c: &mut Canvas) {
    let (w, h) = (c.size.w, c.size.h);
    c.line(point(0., h / 2.), point(w, h / 2.), 1.6, Color::WHITE);
}

fn plus(c: &mut Canvas) {
    let (w, h) = (c.size.w, c.size.h);
    minus(c);
    c.line(point(w / 2., 0.), point(w / 2., h), 1.6, Color::WHITE);
}

fn to_left(c: &mut Canvas) {
    let (w, h) = (c.size.w, c.size.h);
    c.polyline(&[point(w * 0.65, 0.), point(w * 0.2, h / 2.), point(w * 0.65, h)], 1.8, Color::WHITE);
}

fn to_right(c: &mut Canvas) {
    let (w, h) = (c.size.w, c.size.h);
    c.polyline(&[point(w * 0.35, 0.), point(w * 0.8, h / 2.), point(w * 0.35, h)], 1.8, Color::WHITE);
}

#[cfg(test)]
mod tests {
    use organza::{Event, Image, View};

    use super::*;
    use crate::test_support::*;

    const SHAPES: [(u32, u32); 3] = [(400, 200), (100, 300), (50, 50)];
    const NAMES: [&str; 3] = ["Harbour", "Market", "Boat"];

    fn album(ui: &mut Ui) -> Vec<Picture> {
        let add = |(&(w, h), name): (&(u32, u32), &&str)| {
            let image = ui.add_image(Image::new(w, h, vec![255; (w * h * 4) as usize]).unwrap());
            Picture::new(image, *name)
        };
        SHAPES.iter().zip(&NAMES).map(add).collect()
    }

    /// A page with a grid of three pictures, and the images of them.
    fn page(reduced: bool) -> (Film, Vec<Picture>) {
        let mut film = Film::with_motion(div(), reduced);
        let pictures = album(&mut film.ui);
        let root = film.ui.root();
        film.ui.clear_children(root);
        let grid = Theme::light().picture_grid(pictures.clone(), &PictureOptions::default());
        film.ui.append(root, div().size_full().child(grid));
        film.go(0.1);
        (film, pictures)
    }

    fn named(ui: &Ui, label: &str) -> Rect {
        let tree = ui.access_tree();
        tree.iter().find(|n| n.label == label).unwrap_or_else(|| panic!("no {label}")).bounds
    }

    fn click_named(film: &mut Film, label: &str) {
        let at = named(&film.ui, label).center();
        click(&mut film.ui, at);
        film.go(0.);
    }

    /// The label of the open viewer.
    fn said(ui: &Ui) -> Option<String> {
        ui.access_tree().iter().find(|n| n.role == Role::Dialog).map(|n| n.label.clone())
    }

    /// The nodes of the large pictures that are seen, and where they are drawn.
    fn large(ui: &Ui) -> Vec<(ImageId, Rect)> {
        let Some(&viewer) = ui.overlays().last() else { return Vec::new() };
        let mut found = Vec::new();
        let mut nodes = vec![viewer];
        while let Some(id) = nodes.pop() {
            nodes.extend(ui.children(id));
            let paint = ui.paint(id).unwrap();
            if let Some(image) = paint.image.filter(|_| paint.opacity > 0.) {
                found.push((image.id, ui.drawn_bounds(id).unwrap()));
            }
        }
        found
    }

    fn only(ui: &Ui) -> (ImageId, Rect) {
        let large = large(ui);
        assert_eq!(large.len(), 1);
        large[0]
    }

    fn is_near(a: Rect, b: Rect) -> bool {
        [a.x - b.x, a.y - b.y, a.w - b.w, a.h - b.h].into_iter().all(|d| d.abs() < 1.)
    }

    fn drag(film: &mut Film, from: Point, to: Point) {
        press(&mut film.ui, from);
        for step in 1..=10 {
            let t = step as f32 / 10.;
            move_to(&mut film.ui, point(from.x + (to.x - from.x) * t, from.y + (to.y - from.y) * t));
            film.go(0.);
        }
        release(&mut film.ui, to);
        film.go(1.);
    }

    fn wheel(film: &mut Film, pos: Point, by: f32) {
        film.ui.dispatch(Event::MouseMove { pos });
        film.ui.dispatch(Event::Scroll { pos, delta: point(0., by) });
    }

    #[test]
    fn small_pictures_fill_their_rows() {
        assert_eq!(tile(0., 100.), 100.);
        for wide in [90., 100., 207.9, 208., 500., 1000.] {
            let side = tile(wide, 100.);
            let count = ((wide + GAP) / (side + GAP)).floor();
            assert!(side >= 99.9 || count == 1., "{side} in {wide}");
            assert!((count * (side + GAP) - GAP - wide).abs() < 0.2 * count, "{count} of {side} in {wide}");
        }
        let (film, _) = page(true);
        let view = film.ui.viewport();
        let [a, b, c] = NAMES.map(|name| named(&film.ui, name));
        assert!(a.y == b.y && a.w == a.h && a.x == 0., "{a:?} {b:?} {c:?}");
        let last = [a, b, c].into_iter().filter(|r| r.y == a.y).map(|r| r.right()).fold(0., f32::max);
        assert!(view.w - last < a.w + GAP + 1., "{last}");
    }

    #[test]
    fn a_picture_grows_out_of_its_place_and_goes_back_into_it() {
        let (mut film, pictures) = page(false);
        let small = named(&film.ui, "Harbour");
        click(&mut film.ui, small.center());
        assert!(is_near(only(&film.ui).1, small), "{:?} {small:?}", only(&film.ui));
        assert_eq!(said(&film.ui).as_deref(), Some("Harbour, 1 of 3"));
        let mut last = small.w;
        for _ in 0..20 {
            film.go(0.);
            let wide = only(&film.ui).1.w;
            assert!(wide >= last - 0.1);
            last = wide;
        }
        film.rest();
        let (image, whole) = only(&film.ui);
        let view = film.ui.viewport();
        assert_eq!(image, pictures[0].image);
        assert!(
            (whole.w / whole.h - 2.).abs() < 0.02 && whole.x >= BESIDE - 0.1 && whole.y >= ABOVE - 0.1,
            "{whole:?}"
        );
        assert!((whole.center().x - view.w / 2.).abs() < 0.6);
        key(&mut film.ui, "escape");
        film.go(0.1);
        assert!(only(&film.ui).1.w < whole.w);
        film.rest();
        assert!(film.ui.overlays().is_empty());
        let focused = film.ui.focused().and_then(|id| film.ui.bounds(id));
        assert_eq!(focused, Some(small), "the keyboard is where it was");
    }

    #[test]
    fn keys_and_buttons_turn_to_the_next_picture() {
        let (mut film, pictures) = page(false);
        click_named(&mut film, "Harbour");
        film.rest();
        key(&mut film.ui, "right");
        film.go(0.05);
        assert_eq!(large(&film.ui).len(), 2, "both on the way");
        film.rest();
        assert_eq!((only(&film.ui).0, said(&film.ui).unwrap().as_str()), (pictures[1].image, "Market, 2 of 3"));
        key(&mut film.ui, "end");
        film.rest();
        assert_eq!(only(&film.ui).0, pictures[2].image);
        assert_eq!(only(&film.ui).1.w, 50., "a small one is no larger than it is");
        key(&mut film.ui, "right");
        key(&mut film.ui, "home");
        film.rest();
        assert_eq!(only(&film.ui).0, pictures[0].image);
        click_named(&mut film, "Next picture");
        click_named(&mut film, "Next picture");
        film.rest();
        assert_eq!(only(&film.ui).0, pictures[2].image);
        assert!(key(&mut film.ui, "left"), "the button that is off has given the keyboard away");
        film.rest();
        assert_eq!(only(&film.ui).0, pictures[1].image);
    }

    #[test]
    fn the_wheel_zooms_at_the_pointer_and_a_drag_goes_no_farther_than_the_edge() {
        let (mut film, _) = page(false);
        click_named(&mut film, "Harbour");
        film.rest();
        let whole = only(&film.ui).1;
        // A point of the picture, as a share of it, stays under the pointer all the way.
        let at = point(whole.x + whole.w * 0.3, whole.y + whole.h * 0.4);
        for _ in 0..4 {
            wheel(&mut film, at, -200.);
        }
        for _ in 0..30 {
            film.go(0.);
            let now = only(&film.ui).1;
            let (x, y) = ((at.x - now.x) / now.w, (at.y - now.y) / now.h);
            assert!(now.w * 1.0001 >= whole.w && (x - 0.3).abs() < 0.02, "{x} {y} {now:?}");
        }
        film.rest();
        let large = only(&film.ui).1;
        assert!(large.w > whole.w * 3., "{large:?}");
        drag(&mut film, at, point(at.x + 4000., at.y));
        let moved = only(&film.ui).1;
        assert!((moved.x - BESIDE).abs() < 1., "its left edge is in the window: {moved:?}");
        assert!(key(&mut film.ui, "right"));
        film.rest();
        assert!((only(&film.ui).1.x - (moved.x - NUDGE)).abs() < 1., "the arrows move it too");
        assert_eq!(said(&film.ui).as_deref(), Some("Harbour, 1 of 3"));
        key(&mut film.ui, "0");
        film.rest();
        assert!(is_near(only(&film.ui).1, whole));
        for _ in 0..40 {
            key(&mut film.ui, "+");
        }
        film.rest();
        assert!((only(&film.ui).1.w - 400. * MOST).abs() < 1., "{:?}", only(&film.ui));
    }

    #[test]
    fn a_double_press_zooms_in_and_out() {
        let (mut film, _) = page(true);
        click_named(&mut film, "Harbour");
        let whole = only(&film.ui).1;
        let twice = |film: &mut Film| {
            for _ in 0..2 {
                click(&mut film.ui, whole.center());
            }
            film.go(0.);
        };
        twice(&mut film);
        assert!((only(&film.ui).1.w / whole.w - CLOSER).abs() < 0.01);
        film.go(1.);
        twice(&mut film);
        assert!(is_near(only(&film.ui).1, whole));
    }

    #[test]
    fn a_drag_turns_closes_or_does_nothing() {
        let (mut film, pictures) = page(false);
        click_named(&mut film, "Harbour");
        film.rest();
        let middle = only(&film.ui).1.center();
        drag(&mut film, middle, point(middle.x - 30., middle.y));
        assert_eq!(only(&film.ui).0, pictures[0].image, "not far enough");
        drag(&mut film, middle, point(middle.x + 200., middle.y));
        assert_eq!(only(&film.ui).0, pictures[0].image, "nothing comes before the first");
        drag(&mut film, middle, point(middle.x - 200., middle.y));
        assert_eq!(only(&film.ui).0, pictures[1].image);
        drag(&mut film, middle, point(middle.x, middle.y + 40.));
        assert_eq!(film.ui.overlays().len(), 1);
        drag(&mut film, middle, point(middle.x, middle.y + 140.));
        assert!(film.ui.overlays().is_empty(), "pulled out of the viewer");
    }

    #[test]
    fn a_second_drag_goes_on_from_where_the_pictures_are() {
        let (mut film, pictures) = page(false);
        click_named(&mut film, "Harbour");
        film.rest();
        let middle = only(&film.ui).1.center();
        let place = |film: &Film| large(&film.ui).iter().find(|(id, _)| *id == pictures[1].image).unwrap().1.center().x;
        press(&mut film.ui, middle);
        move_to(&mut film.ui, point(middle.x - 150., middle.y));
        release(&mut film.ui, point(middle.x - 150., middle.y));
        film.go(0.);
        // Elsewhere, or it would be a double press.
        press(&mut film.ui, point(middle.x, middle.y + 40.));
        film.go(0.1);
        let before = place(&film);
        move_to(&mut film.ui, point(middle.x - 6., middle.y + 40.));
        let after = place(&film);
        assert!((after - before).abs() < 8., "from {before} to {after}");
    }

    #[test]
    fn two_quick_drags_turn_twice_and_do_not_zoom() {
        let (mut film, pictures) = page(true);
        click_named(&mut film, "Harbour");
        let middle = only(&film.ui).1.center();
        for next in [1, 2] {
            press(&mut film.ui, middle);
            move_to(&mut film.ui, point(middle.x - 150., middle.y));
            release(&mut film.ui, point(middle.x - 150., middle.y));
            film.go(0.);
            assert_eq!(only(&film.ui).0, pictures[next].image);
        }
        assert_eq!(only(&film.ui).1.w, 50., "as large as it is");
    }

    #[test]
    fn a_press_beside_the_picture_closes_and_one_on_it_does_not() {
        let (mut film, _) = page(true);
        click_named(&mut film, "Market");
        let picture = only(&film.ui).1;
        click(&mut film.ui, picture.center());
        film.go(0.);
        assert_eq!(film.ui.overlays().len(), 1);
        click(&mut film.ui, point(picture.x - 20., picture.center().y));
        film.go(0.);
        assert!(film.ui.overlays().is_empty(), "with reduced motion at once");
    }

    #[test]
    fn it_opens_without_a_place_on_the_page_and_not_without_pictures() {
        let (mut film, pictures) = page(false);
        let (theme, options) = (Theme::light(), PictureOptions::default());
        assert!(theme.open_pictures(&mut film.ui, [], 0, &options).is_none());
        let id = theme.open_pictures(&mut film.ui, pictures.clone(), 7, &options);
        assert_eq!((film.ui.overlays(), said(&film.ui).unwrap().as_str()), (vec![id.unwrap()], "Boat, 3 of 3"));
        film.go(0.05);
        // The app may take an image away while it is shown.
        film.ui.remove_image(pictures[2].image);
        film.rest();
        film.ui.set_viewport(organza::size(300., 200.), 1.);
        film.rest();
        key(&mut film.ui, "left");
        film.rest();
        let whole = only(&film.ui).1;
        assert!(whole.right() <= 300. && whole.bottom() <= 200. && whole.h > 0., "{whole:?}");
        key(&mut film.ui, "escape");
        film.rest();
        assert!(film.ui.overlays().is_empty());
    }

    #[test]
    fn a_page_that_is_drawn_again_has_its_new_pictures_as_large_as_the_others() {
        let mut film = Film::with_motion(div(), true);
        let pictures = album(&mut film.ui);
        let view = View::new(2, move |&count: &usize, _: &View<usize>| {
            let grid = Theme::light().picture_grid(pictures[3 - count..].to_vec(), &PictureOptions::default());
            div().size_full().child(grid)
        });
        let root = film.ui.root();
        film.ui.clear_children(root);
        film.ui.append(root, view.el());
        film.go(0.1);
        let side = named(&film.ui, "Boat").w;
        view.update(&mut film.ui, |count| *count = 3);
        film.go(0.1);
        assert_eq!([named(&film.ui, "Harbour").w, named(&film.ui, "Boat").w], [side; 2]);
        click_named(&mut film, "Market");
        assert_eq!(said(&film.ui).as_deref(), Some("Market, 2 of 3"));
    }
}
