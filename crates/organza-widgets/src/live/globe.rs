//! A globe with places on it, and light that flies between them.

use std::cell::{Cell, RefCell};
use std::f32::consts::{PI, TAU};
use std::rc::{Rc, Weak};
use std::time::Duration;

use organza::{
    Canvas, Color, Corners, Cursor, DragEvent, DragPhase, El, Lasting, Local, NodeId, Point, Rect, Size, Slot, Ui,
    canvas, div, point,
};

use super::{Keyboard, Marks, Tip, along, marks, tell};
use crate::Theme;
use crate::callback::Callback;
use crate::effects::ease_out;
use crate::effects::follow::{Moves, Spring};
use crate::glance::dot;
use crate::show::roll;
use crate::theme::DISABLED;
use crate::value::Given;

/// The side of a globe that the app does not size, and the share of it that the ball takes: the ways need the rest.
const SIDE: f32 = 320.;
const BALL: f32 = 0.82;

/// Where there is land: a bit for each degree, from 90° north to the south and from 180° west to the east. It was made
/// from the map of the land of Natural Earth at 1:50,000,000, which is in the public domain.
static LAND: &[u8; 180 * 45] = include_bytes!("land.bin");

/// The space between two dots of the land as a share of the radius, and its ends in pixels.
const PITCH: f32 = 0.036;
const PITCHES: (f32, f32) = (3.4, 8.);
/// How many discs the ball is painted with, from its edge to its brightest place.
const RINGS: usize = 28;
/// The radius of a dot as a share of that space.
const DOT: f32 = 0.34;
/// The canvas always draws a number of shapes that this divides, so that few frames have another number than the last.
const ROUND: usize = 256;

/// How long a light flies, from the shortest way to one half around the world, in seconds.
const FLIGHT: (f32, f32) = (1.1, 2.6);
/// How long the wave takes that a light makes where it lands, and how far it goes, in radians.
const WAVE: f32 = 1.1;
const REACH: f32 = 0.34;
/// The time from the start of one standing way to that of the next, and the least time from one light on a way to the next.
const APART: f32 = 0.62;
const AGAIN: f32 = 3.4;
/// The length of the tail of a light, as a share of its way.
const TAIL: f32 = 0.55;
/// How far around the pointer the dots swell, in radians.
const NEAR: f32 = 0.3;

/// How fast the globe turns by itself, in degrees a second.
const SPIN: f32 = 6.;
/// How far the user can turn it to the poles, in degrees.
const STEEP: f32 = 75.;
/// How long it rests on a place that it was turned to, in seconds.
const STAY: f32 = 4.;
/// How far the pointer goes before a press is a drag, and how near to a place it marks it.
const SLOP: f32 = 4.;
const CATCH: f32 = 14.;

type Vec3 = [f32; 3];

fn dot3(a: Vec3, b: Vec3) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// The point of the ball with radius 1 at a latitude and a longitude in degrees: y goes north, and z to 0° east.
fn on_ball(latitude: f64, longitude: f64) -> Vec3 {
    let (lat, lon) = (latitude.to_radians(), longitude.to_radians());
    [(lat.cos() * lon.sin()) as f32, lat.sin() as f32, (lat.cos() * lon.cos()) as f32]
}

/// Whether there is land at a latitude and a longitude in degrees.
fn is_land(latitude: f32, longitude: f32) -> bool {
    let row = (90. - latitude).clamp(0., 179.) as usize;
    let column = (longitude + 180.).rem_euclid(360.) as usize % 360;
    LAND[row * 45 + column / 8] & (128 >> (column % 8)) != 0
}

/// The dots of the land, `step` radians from each other.
fn land(step: f32) -> Vec<Vec3> {
    let rows = (PI / step).round().max(8.) as usize;
    let mut dots = Vec::new();
    for row in 0..rows {
        let latitude = 90. - (row as f32 + 0.5) * 180. / rows as f32;
        let count = (TAU * latitude.to_radians().cos() / step).round().max(1.) as usize;
        for i in 0..count {
            // The dots of each second row stand between those of the others.
            let longitude = (i as f32 + 0.5 * (row % 2) as f32) * 360. / count as f32 - 180.;
            if is_land(latitude, longitude) {
                dots.push(on_ball(f64::from(latitude), f64::from(longitude)));
            }
        }
    }
    dots
}

/// From where the ball is seen.
#[derive(Clone, Copy)]
struct Eye {
    lon: (f32, f32),
    lat: (f32, f32),
}

impl Eye {
    /// Over a latitude and a longitude in degrees.
    fn over(lat: f32, lon: f32) -> Eye {
        Eye { lon: lon.to_radians().sin_cos(), lat: lat.to_radians().sin_cos() }
    }

    /// A point of the ball as it is seen: x goes to the right, y up, and z to the eye.
    fn see(&self, [x, y, z]: Vec3) -> Vec3 {
        let ((sin, cos), (sin_lat, cos_lat)) = (self.lon, self.lat);
        let (x, z) = (x * cos - z * sin, x * sin + z * cos);
        [x, y * cos_lat - z * sin_lat, y * sin_lat + z * cos_lat]
    }
}

/// A place on a [`Globe`].
#[derive(Clone, Debug, PartialEq)]
pub struct GlobePlace {
    name: String,
    note: String,
    latitude: f64,
    longitude: f64,
    size: f32,
    color: Option<Color>,
}

impl GlobePlace {
    /// A place with its name, which shows at the pointer, and where it is in degrees: `latitude` to the north and
    /// `longitude` to the east. Baku is at 40.4 and 49.9, and New York at 40.7 and -74.
    pub fn new(name: impl Into<String>, latitude: f64, longitude: f64) -> GlobePlace {
        let real = |degrees: f64| if degrees.is_finite() { degrees } else { 0. };
        GlobePlace {
            name: name.into(),
            note: String::new(),
            latitude: real(latitude).clamp(-90., 90.),
            longitude: real(longitude).rem_euclid(360.),
            size: 1.,
            color: None,
        }
    }

    /// Words that show after the name, such as how many are there.
    pub fn note(mut self, note: impl Into<String>) -> GlobePlace {
        self.note = note.into();
        self
    }

    /// How large its dot is: 1 is the usual size, and one from 1.5 on has a light around it.
    pub fn size(mut self, size: f32) -> GlobePlace {
        self.size = if size.is_finite() { size.clamp(0.2, 6.) } else { 1. };
        self
    }

    /// Draws the place, and the light that starts from it, in `color` and not in that of the globe.
    pub fn color(mut self, color: Color) -> GlobePlace {
        self.color = Some(color);
        self
    }
}

/// A light on its way from one place to another.
#[derive(Clone, Copy, Debug)]
struct Flight {
    from: usize,
    to: usize,
    /// How long it has flown, in seconds.
    age: f32,
}

/// What the app gave to a globe. It outlives the nodes, which are made anew for each page that the globe comes to.
struct Source {
    theme: Given<Theme>,
    places: Given<Vec<GlobePlace>>,
    ways: Given<Vec<(usize, usize)>>,
    color: Cell<Option<Color>>,
    spin: Cell<f32>,
    facing: Cell<Option<(f32, f32)>>,
    on_pick: RefCell<Option<Callback<usize>>>,
    /// The nodes that show it.
    shown_by: RefCell<Weak<State>>,
}

/// How the globe stands and turns.
#[derive(Clone, Copy, Debug, Default)]
struct Turn {
    /// The latitude and the longitude that face the eye, in degrees.
    at: [f32; 2],
    /// The latitude that it goes back to while it turns by itself.
    home: f32,
    /// How fast they change, in degrees a second.
    speed: [f32; 2],
    /// Where it goes to, if the app or a key said so.
    goal: Option<[f32; 2]>,
    /// How long it still rests there.
    rest: f32,
    /// Whether the user holds it, how far that has turned it since the last frame, and how far the pointer went.
    held: bool,
    pulled: [f32; 2],
    gone: f32,
    last: Point,
}

/// The way from one longitude to another by the shorter side.
fn shorter(from: f32, to: f32) -> f32 {
    (to - from + 180.).rem_euclid(360.) - 180.
}

impl Turn {
    /// Goes on for `secs`. `spin` is how fast it is to turn, or None while the user looks at a place. Returns whether it moves.
    fn step(&mut self, secs: f32, spin: Option<f32>) -> bool {
        if self.held {
            for (speed, pulled) in self.speed.iter_mut().zip(&mut self.pulled) {
                let now = if secs > 0. { std::mem::take(pulled) / secs } else { *speed };
                *speed += (now.clamp(-600., 600.) - *speed) * (1. - (-secs * 22.).exp());
            }
            return true;
        }
        if let Some(goal) = self.goal {
            const QUICK: f32 = 5.;
            // Small steps keep it stable at any rate of frames.
            let steps = (secs / 0.004).ceil().max(1.);
            let left = |at: [f32; 2]| [goal[0] - at[0], shorter(at[1], goal[1])];
            for _ in 0..steps as u32 {
                let (left, secs) = (left(self.at), secs / steps);
                for ((at, speed), left) in self.at.iter_mut().zip(&mut self.speed).zip(left) {
                    *speed += (left * QUICK * QUICK - 2. * QUICK * *speed) * secs;
                    *at += *speed * secs;
                }
            }
            let left = left(self.at);
            if left.iter().all(|left| left.abs() < 0.2) && self.speed.iter().all(|speed| speed.abs() < 2.) {
                (self.goal, self.speed, self.rest) = (None, [0.; 2], STAY);
            }
            return true;
        }
        self.rest = (self.rest - secs).max(0.);
        let aim = spin.filter(|_| self.rest == 0.);
        let calm = if aim.is_some() { 1.6 } else { 5. };
        let kept = (-secs * calm).exp();
        self.speed[0] *= (-secs * 3.).exp();
        self.speed[1] = aim.unwrap_or(0.) + (self.speed[1] - aim.unwrap_or(0.)) * kept;
        for (at, speed) in self.at.iter_mut().zip(self.speed) {
            *at += speed * secs;
        }
        if aim.is_some_and(|spin| spin != 0.) {
            // Slowly, as soon as a throw is over.
            let calm = (1. - self.speed[0].abs() / 20.).max(0.);
            self.at[0] += (self.home - self.at[0]) * (1. - (-secs * 0.45 * calm).exp());
        }
        self.at = [self.at[0].clamp(-STEEP, STEEP), self.at[1].rem_euclid(360.)];
        let moves = self.speed.iter().any(|speed| speed.abs() > 0.05);
        if !moves {
            self.speed = [0.; 2];
        }
        moves || self.rest > 0. || aim.is_some_and(|spin| spin != 0.)
    }

    /// Is at its goal at once, for reduced motion.
    fn jump(&mut self) {
        if let Some(goal) = self.goal.take() {
            self.at = goal;
        }
        (self.speed, self.rest, self.pulled) = ([0.; 2], 0., [0.; 2]);
    }
}

struct State {
    source: RefCell<Rc<Source>>,
    turn: RefCell<Turn>,
    /// The lights that the app has sent.
    flights: RefCell<Vec<Flight>>,
    /// How long the lights of the standing ways have flown, in seconds.
    time: Cell<f64>,
    /// Whether nothing flies, with reduced motion.
    is_still: Cell<bool>,
    marked: Cell<Option<usize>>,
    keyboard: Keyboard,
    /// How much the words at the marked place are seen.
    told: Cell<Spring>,
    /// Where the pointer is on the canvas, and how much the dots there swell.
    pointer: Cell<Point>,
    near: Cell<Spring>,
    /// The dots of the land for a space between them.
    dots: RefCell<(f32, Rc<Vec<Vec3>>)>,
    root: Slot,
    face: Slot,
    hand: Slot,
    tip: Tip,
    moves: RefCell<Moves>,
    me: Weak<State>,
}

/// A globe with places on it, and light that flies between them. Make one with [`Theme::globe`], say what it does with
/// [`Globe::ways`], [`Globe::spin`] and [`Globe::on_pick`], and put its [`Globe::el`] on the page. When something happens,
/// [`Globe::send`] has a light fly there. A clone is the same globe.
///
/// ```
/// use organza::{Ui, div, size, text::FakeText};
/// use organza_widgets::{GlobePlace, Theme};
///
/// let places = [
///     GlobePlace::new("Baku", 40.4, 49.9).note("1,240 online").size(1.6),
///     GlobePlace::new("Tokyo", 35.7, 139.7).note("310 online"),
///     GlobePlace::new("Nairobi", -1.3, 36.8),
/// ];
/// let globe = Theme::light().globe(places).ways([(0, 1), (2, 0)]);
/// let page = div().size_full().child(globe.el().access_label("Who is online"));
/// let mut ui = Ui::new(Box::new(FakeText::default()), size(400., 400.), 1., page);
/// ui.prepare();
/// globe.send(&mut ui, 1, 2);
/// ```
#[derive(Clone)]
pub struct Globe(Rc<Source>);

impl Theme {
    /// A globe whose land is made of dots, with `places` on it. It turns by itself. The user turns it with the pointer and
    /// can throw it, and the dots near the pointer swell. The pointer on a place shows its name and note, and so do the
    /// arrow keys, Home and End while the globe has the focus: it turns to that place, and a screen reader says it. It is
    /// 320 px wide and high unless the app sets a `size`. Give it an `access_label` with what it shows. With reduced motion
    /// it stands still, and the ways between places are lines. See [`Globe`].
    pub fn globe(&self, places: impl IntoIterator<Item = GlobePlace>) -> Globe {
        Globe(Rc::new(Source {
            theme: Given::new(self.clone()),
            places: Given::new(places.into_iter().collect()),
            ways: Given::new(Vec::new()),
            color: Cell::new(None),
            spin: Cell::new(SPIN),
            facing: Cell::new(None),
            on_pick: RefCell::default(),
            shown_by: RefCell::default(),
        }))
    }
}

impl Globe {
    /// Ways on which light flies again and again, each from one place to another by their numbers. One with a number that
    /// no place has is not drawn.
    pub fn ways(self, ways: impl IntoIterator<Item = (usize, usize)>) -> Globe {
        self.0.ways.take(&Given::new(ways.into_iter().collect()));
        self
    }

    /// The colour of the places and of the light. Without it that is the colour of the first series of a chart.
    pub fn color(self, color: Color) -> Globe {
        self.0.color.set(Some(color));
        self
    }

    /// How fast the globe turns by itself, in degrees a second to the east. It is 6 at first. With 0 it stands still, and
    /// asks for no frame while no light flies. One that turns also goes back to its first latitude, after a throw.
    pub fn spin(self, degrees: f32) -> Globe {
        self.0.spin.set(if degrees.is_finite() { degrees.clamp(-180., 180.) } else { 0. });
        self
    }

    /// The latitude and the longitude that face the user at first. Without it that is near the first place.
    pub fn facing(self, latitude: f64, longitude: f64) -> Globe {
        let place = GlobePlace::new("", latitude, longitude);
        self.0.facing.set(Some((place.latitude as f32, place.longitude as f32)));
        self
    }

    /// Calls `f` with the number of a place that the user presses, or that is marked when they press Enter.
    pub fn on_pick(self, f: impl FnMut(&mut Ui, usize) + 'static) -> Globe {
        self.0.on_pick.replace(Some(Callback::new(f)));
        self
    }

    /// The globe for the page. It has one place there.
    pub fn el(&self) -> El {
        let source = self.0.clone();
        let theme = source.theme.get();
        let places = source.places.get();
        let first = places.first().map_or((20., 15.), |place| (place.latitude as f32 * 0.5, place.longitude as f32));
        let (lat, lon) = source.facing.get().unwrap_or(first);
        let lat = lat.clamp(-STEEP, STEEP);
        let state = Rc::new_cyclic(|me| State {
            source: RefCell::new(source),
            turn: RefCell::new(Turn { at: [lat, lon], home: lat, ..Turn::default() }),
            flights: RefCell::default(),
            time: Cell::new(0.),
            is_still: Cell::new(false),
            marked: Cell::new(None),
            keyboard: Keyboard::default(),
            told: Cell::default(),
            pointer: Cell::default(),
            near: Cell::default(),
            dots: RefCell::default(),
            root: Slot::default(),
            face: Slot::default(),
            hand: Slot::default(),
            tip: Tip::default(),
            moves: RefCell::default(),
            me: me.clone(),
        });
        self.0.shown_by.replace(Rc::downgrade(&state));
        let shared = Local::of(&state);
        let (dragged, clicked) = (shared.clone(), shared.clone());
        marks(div(), &shared, &theme)
            .slot(&state.root)
            .relative()
            .flex_shrink_0()
            .size(SIDE)
            .rounded_full()
            .cursor(Cursor::Grab)
            .disabled_opacity(DISABLED)
            .on_drag(move |ui, _, event| dragged.get().drag(ui, &event))
            .on_click(move |ui, _| clicked.get().pick(ui))
            .children(state.parts())
    }

    /// Has a light fly from the place `from` to the place `to` once, for something that happened now. Where it lands a wave
    /// runs over the land. With reduced motion nothing flies.
    pub fn send(&self, ui: &mut Ui, from: usize, to: usize) {
        let Some(state) = self.page() else { return };
        let count = state.places().len();
        if from < count && to < count && from != to && !ui.reduced_motion() {
            state.flights.borrow_mut().push(Flight { from, to, age: 0. });
            state.wake(ui);
        }
    }

    /// Turns the globe until the place `place` faces the user. It rests there for a while.
    pub fn turn_to(&self, ui: &mut Ui, place: usize) {
        if let Some(state) = self.page() {
            state.turn_to(ui, place);
        }
    }

    /// Shows other places and other ways between them. The globe turns on as before.
    pub fn set(
        &self,
        ui: &mut Ui,
        places: impl IntoIterator<Item = GlobePlace>,
        ways: impl IntoIterator<Item = (usize, usize)>,
    ) {
        self.0.places.take(&Given::new(places.into_iter().collect()));
        self.0.ways.take(&Given::new(ways.into_iter().collect()));
        if let Some(state) = self.page() {
            state.renew(ui);
        }
    }

    fn page(&self) -> Option<Rc<State>> {
        self.0.shown_by.borrow().upgrade()
    }
}

/// Where a globe is on its canvas.
fn ball(size: Size) -> (Point, f32) {
    (point(size.w / 2., size.h / 2.), size.w.min(size.h) / 2. * BALL)
}

/// How a way goes: along the ball from one place to the other, and over it in between.
struct Arc {
    from: Vec3,
    to: Vec3,
    angle: f32,
    sin: f32,
}

impl Arc {
    fn new(from: Vec3, mut to: Vec3) -> Arc {
        if dot3(from, to) < -0.999 {
            // Between two places on opposite sides any way is as good, so it goes a little beside.
            let aside = if from[1].abs() < 0.9 { [0., 0.06, 0.] } else { [0.06, 0., 0.] };
            to = [to[0] + aside[0], to[1] + aside[1], to[2] + aside[2]];
            let long = dot3(to, to).sqrt();
            to = to.map(|v| v / long);
        }
        let angle = dot3(from, to).clamp(-1., 1.).acos();
        Arc { from, to, angle, sin: angle.sin() }
    }

    /// The point at the share `t` of the way.
    fn at(&self, t: f32) -> Vec3 {
        let (a, b) = if self.sin < 1e-3 {
            (1. - t, t)
        } else {
            (((1. - t) * self.angle).sin() / self.sin, (t * self.angle).sin() / self.sin)
        };
        let up = 1. + (0.05 + 0.13 * self.angle) * 4. * t * (1. - t);
        [0, 1, 2].map(|i| (self.from[i] * a + self.to[i] * b) * up)
    }

    /// How long a light takes for it, in seconds.
    fn time(&self) -> f32 {
        FLIGHT.0 + (FLIGHT.1 - FLIGHT.0) * self.angle / PI
    }
}

/// A wave that runs from where a light has landed.
struct Wave {
    from: Vec3,
    /// How far it has come, in radians, and how strong it still is.
    far: f32,
    strong: f32,
    color: Color,
}

/// How much is seen of a point at `z`: what is at the edge of the ball fades.
fn seen(z: f32) -> f32 {
    (z * 5.).clamp(0., 1.)
}

impl State {
    fn source(&self) -> Rc<Source> {
        self.source.borrow().clone()
    }

    fn places(&self) -> Rc<Vec<GlobePlace>> {
        self.source().places.get()
    }

    fn color(&self) -> Color {
        let source = self.source();
        source.color.get().unwrap_or_else(|| source.theme.get().series_color(0))
    }

    fn eye(&self) -> Eye {
        let [lat, lon] = self.turn.borrow().at;
        Eye::over(lat, lon)
    }

    fn size(&self, ui: &Ui) -> Size {
        self.root.get().and_then(|root| ui.layout_size(root)).unwrap_or_default()
    }

    /// Where a place is seen on the canvas, and how near to the eye it is.
    fn seen_at(&self, place: &GlobePlace, size: Size) -> (Point, f32) {
        let (middle, radius) = ball(size);
        let [x, y, z] = self.eye().see(on_ball(place.latitude, place.longitude));
        (point(middle.x + x * radius, middle.y - y * radius), z)
    }

    /// The nodes in the root.
    fn parts(&self) -> [El; 3] {
        let (paints, wakes) = (self.me.clone(), self.me.clone());
        let face = canvas(move |c: &mut Canvas| {
            if let Some(state) = paints.upgrade() {
                state.paint(c);
            }
        });
        let face = face.slot(&self.face).ignore_pointer().access_hidden().absolute().left(0.).top(0.).size_full();
        let face = face.animate_own(Duration::ZERO, move |ui, _, _| {
            if let Some(state) = wakes.upgrade() {
                state.wake(ui);
            }
        });
        // It lies over a place that can be pressed, so that the pointer is a hand there.
        let hand = div().slot(&self.hand).access_hidden().absolute().left(-CATCH).top(-CATCH).size(2. * CATCH).hidden();
        // The globe turns without its page being drawn again.
        let turning = div().absolute().left(0.).top(0.).size_full().layer().child(face);
        [turning, hand.cursor(Cursor::Pointer), self.tip.el(&self.source().theme.get())]
    }

    /// Moves on until nothing does.
    fn wake(&self, ui: &mut Ui) {
        let (Some(face), Some(state)) = (self.face.get(), self.me.upgrade()) else { return };
        let moves = self.moves.borrow().clone();
        roll(ui, face, &moves, Rc::new(move |ui, _: NodeId, secs| state.step(ui, secs)));
    }

    fn step(&self, ui: &mut Ui, secs: Option<f32>) -> bool {
        let (mut told, mut near) = (self.told.get(), self.near.get());
        let mut moves = false;
        self.is_still.set(secs.is_none());
        match secs {
            Some(secs) => {
                let source = self.source();
                let looks = self.marked.get().is_some();
                moves |= self.turn.borrow_mut().step(secs, (!looks).then_some(source.spin.get()));
                self.time.set(self.time.get() + f64::from(secs));
                let mut flights = self.flights.borrow_mut();
                flights.iter_mut().for_each(|flight| flight.age += secs);
                flights.retain(|flight| flight.age < FLIGHT.1 + WAVE);
                moves |= !flights.is_empty() || !source.ways.get().is_empty();
                told.step(secs, 22., 1.);
                near.step(secs, 12., 1.);
            }
            None => {
                self.turn.borrow_mut().jump();
                self.flights.take();
                told.jump();
                near.jump();
            }
        }
        moves |= !told.rests(0.004) | !near.rests(0.004);
        self.told.set(told);
        self.near.set(near);
        self.draw(ui);
        moves
    }

    /// Draws the globe as it stands, with the words at the marked place.
    fn draw(&self, ui: &mut Ui) {
        if let Some(face) = self.face.get() {
            ui.repaint(face);
        }
        let size = self.size(ui);
        let place = self.marked.get().and_then(|at| self.places().get(at).cloned());
        let (at, z) = place.as_ref().map_or_else(Default::default, |place| self.seen_at(place, size));
        match place {
            Some(place) => self.tip.put(ui, at, 12. + 3. * place.size, size, self.told.get().now * seen(z)),
            None => self.tip.hide(ui),
        }
        if let Some(hand) = self.hand.get() {
            ui.set_paint(hand, |p| p.transform.translate = at);
        }
    }

    fn drag(&self, ui: &mut Ui, event: &DragEvent) {
        let (_, radius) = ball(self.size(ui));
        {
            let turn = &mut *self.turn.borrow_mut();
            match event.phase {
                DragPhase::Start => (turn.gone, turn.last, turn.pulled) = (0., event.pos, [0.; 2]),
                DragPhase::Move => {
                    let by = point(event.pos.x - turn.last.x, event.pos.y - turn.last.y);
                    turn.last = event.pos;
                    turn.gone += by.x.hypot(by.y);
                    if turn.gone > SLOP && radius > 0. {
                        (turn.held, turn.goal, turn.rest) = (true, None, 0.);
                        let [lat, lon] = [by.y, -by.x].map(|by| (by / radius).to_degrees());
                        let to = (turn.at[0] + lat).clamp(-STEEP, STEEP);
                        turn.pulled = [turn.pulled[0] + to - turn.at[0], turn.pulled[1] + lon];
                        turn.at = [to, (turn.at[1] + lon).rem_euclid(360.)];
                    }
                }
                DragPhase::End => turn.held = false,
            }
        }
        self.wake(ui);
    }

    /// Tells the app of the marked place, unless the press was a drag.
    fn pick(&self, ui: &mut Ui) {
        let was_drag = std::mem::take(&mut self.turn.borrow_mut().gone) > SLOP;
        if let (false, Some(at)) = (was_drag, self.marked.get())
            && let Some(on_pick) = &*self.source().on_pick.borrow()
        {
            on_pick.call(ui, at);
        }
    }

    fn turn_to(&self, ui: &mut Ui, place: usize) {
        let Some(place) = self.places().get(place).cloned() else { return };
        // From a little beside the place the ball looks round.
        let goal = [(place.latitude as f32 * 0.7).clamp(-STEEP, STEEP), place.longitude as f32];
        {
            let turn = &mut *self.turn.borrow_mut();
            (turn.goal, turn.held) = (Some(goal), false);
        }
        self.wake(ui);
    }

    /// Shows what the app has given it now.
    fn renew(&self, ui: &mut Ui) {
        let places = self.places();
        self.flights.borrow_mut().retain(|flight| flight.from.max(flight.to) < places.len());
        self.show(ui, self.marked.get().filter(|&at| at < places.len()));
        self.wake(ui);
    }

    /// Makes the nodes in the root anew, for another theme.
    fn remake(&self, ui: &mut Ui) {
        let Some(root) = self.root.get() else { return };
        ui.clear_children(root);
        self.moves.replace(Moves::default());
        for part in self.parts() {
            ui.append(root, part);
        }
    }

    /// Says what the place `at` is, and marks it.
    fn show(&self, ui: &mut Ui, at: Option<usize>) {
        self.marked.set(at);
        let place = at.and_then(|at| self.places().get(at).cloned());
        let (name, note) = place.map_or_else(Default::default, |place| (place.name, place.note));
        tell(ui, &self.root, &name, &note);
        let is_said = !name.is_empty() || !note.is_empty();
        if is_said {
            self.tip.say(ui, &name, &note);
        }
        let mut told = self.told.get();
        if !is_said {
            told = Spring::default();
        }
        told.aim = f32::from(u8::from(is_said));
        self.told.set(told);
        if let Some(hand) = self.hand.get() {
            let shows = at.is_some() && self.source().on_pick.borrow().is_some();
            let display = if shows { organza::style::Display::Flex } else { organza::style::Display::None };
            ui.set_style(hand, |s| s.display = display);
        }
    }

    fn paint(&self, c: &mut Canvas) {
        let source = self.source();
        let (theme, places, color) = (source.theme.get(), source.places.get(), self.color());
        let (middle, radius) = ball(c.size);
        if radius < 1. {
            return;
        }
        let eye = self.eye();
        let on_page = |[x, y, _]: Vec3| point(middle.x + x * radius, middle.y - y * radius);

        // The light around the ball, the ball, and the light on it.
        let is_dark = theme.surface.r + theme.surface.g + theme.surface.b < 1.5;
        let all = Rect::new(0., 0., c.size.w, c.size.h);
        c.glow(middle, radius * 1.2, color.opacity(if is_dark { 0.26 } else { 0.1 }), all, Corners::all(0.));
        let rim = theme.surface.lerp(theme.muted, if is_dark { 0.34 } else { 0.24 });
        let day = if is_dark { theme.surface.lerp(Color::BLACK, 0.35) } else { theme.surface };
        // Each disc is a little brighter than the one around it, and nearer to where the light comes from.
        for ring in 0..RINGS {
            let share = ring as f32 / (RINGS - 1) as f32;
            let inner = radius * (1. - share * 0.98).cbrt();
            let off = (radius - inner) * 0.6;
            dot(c, point(middle.x - off * 0.66, middle.y - off * 0.75), inner, rim.lerp(day, share));
        }

        // The lights that fly, and the waves of those that have landed.
        let place_color = |place: &GlobePlace| place.color.unwrap_or(color);
        let mut flights: Vec<(Arc, Option<f32>, f32, [Color; 2])> = Vec::new();
        let mut waves: Vec<Wave> = Vec::new();
        let ways = source.ways.get();
        let again = (ways.len() as f32 * APART).max(AGAIN + WAVE);
        let is_still = self.is_still.get();
        let standing = ways.iter().enumerate().map(|(i, &(from, to))| {
            let age = (self.time.get() - f64::from(i as f32 * APART)).rem_euclid(f64::from(again)) as f32;
            // The first lights start one after the other.
            let began = self.time.get() >= f64::from(i as f32 * APART);
            (Flight { from, to, age }, began && !is_still, if is_still { 0.8 } else { 0.2 })
        });
        for (flight, flies, line) in standing.chain(self.flights.borrow().iter().map(|&flight| (flight, true, 0.))) {
            let (Some(from), Some(to)) = (places.get(flight.from), places.get(flight.to)) else { continue };
            if flight.from == flight.to {
                continue;
            }
            let ends = [from, to].map(|place| eye.see(on_ball(place.latitude, place.longitude)));
            let (arc, inks) = (Arc::new(ends[0], ends[1]), [place_color(from), place_color(to)]);
            let landed = (flight.age - arc.time()) / WAVE;
            if flies && (0. ..1.).contains(&landed) {
                let (far, strong) = (REACH * ease_out(landed), 1. - landed);
                waves.push(Wave { from: ends[1], far, strong, color: inks[1] });
            }
            flights.push((arc, flies.then_some(flight.age), line, inks));
        }

        // The land.
        let pitch = (radius * PITCH).clamp(PITCHES.0, PITCHES.1);
        let step = pitch / radius;
        if self.dots.borrow().0 != step {
            self.dots.replace((step, Rc::new(land(step))));
        }
        let dots = self.dots.borrow().1.clone();
        let near = self.near.get().now;
        let spot = {
            let p = self.pointer.get();
            let (x, y) = ((p.x - middle.x) / radius, (middle.y - p.y) / radius);
            let far = x * x + y * y;
            (near > 0.01 && far < 1.).then(|| [x, y, (1. - far).sqrt()])
        };
        let ink = if is_dark { theme.muted } else { theme.muted.lerp(theme.text, 0.12) };
        let mut drawn = 0;
        for &at in dots.iter() {
            let p = eye.see(at);
            if p[2] < 0.03 {
                continue;
            }
            let (mut lit, mut light) = (0., color);
            if let Some(spot) = spot {
                let cos = dot3(p, spot);
                if cos > 1. - NEAR * NEAR / 2. {
                    let share = 1. - (2. * (1. - cos)).max(0.).sqrt() / NEAR;
                    lit = share * share * (3. - 2. * share) * near;
                }
            }
            for wave in &waves {
                let cos = dot3(p, wave.from);
                if cos > 1. - REACH * REACH / 2. {
                    let off = ((2. * (1. - cos)).max(0.).sqrt() - wave.far).abs() / 0.07;
                    let share = (1. - off * off).max(0.) * (wave.strong * 1.7).min(1.);
                    if share > lit {
                        (lit, light) = (share, wave.color);
                    }
                }
            }
            let side = pitch * DOT * (0.5 + 0.5 * p[2]) * (1. + 0.55 * lit);
            let faint = ink.opacity(0.16 + 0.68 * p[2]);
            dot(c, on_page(p), side, if lit > 0. { faint.lerp(light, lit) } else { faint });
            drawn += 1;
        }

        for (arc, age, line, inks) in &flights {
            drawn += fly(c, arc, *age, *line, *inks, radius, on_page);
        }

        for (at, place) in places.iter().enumerate() {
            let p = eye.see(on_ball(place.latitude, place.longitude));
            let (shown, ink, at_page) = (seen(p[2]), place_color(place), on_page(p));
            let marked = if self.marked.get() == Some(at) { self.told.get().now } else { 0. };
            let side = (radius * 0.022).clamp(2.6, 5.) * place.size * (1. + 0.35 * marked);
            let halo = ((place.size - 1.) * 0.44).clamp(0., 0.22).max(0.26 * marked);
            dot(c, at_page, side * 2.3, ink.opacity(halo * shown));
            dot(c, at_page, side + 1.5, theme.surface.opacity(shown));
            dot(c, at_page, side, ink.opacity(shown));
        }

        for _ in 0..(drawn as usize).next_multiple_of(ROUND) - drawn as usize {
            c.rect(Rect::default(), Color::TRANSPARENT);
        }
    }
}

/// Draws a way as a line that is `line` strong, with the light that has flown on it for `age` seconds. Returns how many shapes that took.
fn fly(
    c: &mut Canvas,
    arc: &Arc,
    age: Option<f32>,
    line: f32,
    inks: [Color; 2],
    radius: f32,
    on_page: impl Fn(Vec3) -> Point,
) -> u32 {
    let pieces = (arc.angle * radius / 7.).clamp(12., 56.) as usize;
    let head = age.map(|age| {
        let t = (age / arc.time()).min(1.);
        // It gets going softly. The tail comes in after the head has landed.
        let gone = t * t * (2. - t);
        gone + TAIL * ((age - arc.time()) / (WAVE * 0.5)).clamp(0., 1.)
    });
    let mut drawn = 0;
    let mut before = arc.at(0.);
    for i in 1..=pieces {
        let t = i as f32 / pieces as f32;
        let now = arc.at(t);
        // What is behind the ball is not seen, and what looks out behind it is faint.
        let is_free = now[2] > 0. || now[0].hypot(now[1]) > 1.;
        let from = std::mem::replace(&mut before, now);
        if !is_free {
            continue;
        }
        let depth = (0.65 + 0.7 * now[2]).clamp(0.2, 1.);
        let tail = head.filter(|&head| t <= head).map_or(0., |head| (1. - (head - t) / TAIL).max(0.));
        let strong = line + (1. - line) * tail * tail;
        if strong > 0.01 {
            let ink = inks[0].lerp(inks[1], t).opacity(strong * depth);
            c.line(on_page(from), on_page(now), 1.2 + 1.4 * tail, ink);
            drawn += 1;
        }
    }
    if let Some(head) = head.filter(|&head| head > 0. && head < 1.) {
        let p = arc.at(head);
        if p[2] > 0. || p[0].hypot(p[1]) > 1. {
            let ink = inks[0].lerp(inks[1], head);
            dot(c, on_page(p), 6., ink.opacity(0.22));
            dot(c, on_page(p), 2.6, ink);
            drawn += 2;
        }
    }
    drawn
}

impl Marks for State {
    fn marked(&self) -> Option<usize> {
        self.marked.get()
    }

    fn keyboard(&self) -> &Keyboard {
        &self.keyboard
    }

    fn mark(self: &Rc<Self>, ui: &mut Ui, at: Option<usize>) {
        if self.marked.get() != at {
            self.show(ui, at);
            self.wake(ui);
        }
    }

    fn at(&self, ui: &Ui, p: Point) -> Option<usize> {
        if self.turn.borrow().held {
            return None;
        }
        let (places, size) = (self.places(), self.size(ui));
        let far = |place: &GlobePlace| {
            let (at, z) = self.seen_at(place, size);
            (z > 0.1).then_some((at.x - p.x).hypot(at.y - p.y))
        };
        let near = places.iter().enumerate().filter_map(|(i, place)| Some((i, far(place)?)));
        near.filter(|(_, far)| *far < CATCH).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i)
    }

    fn first(&self) -> Option<usize> {
        (!self.places().is_empty()).then_some(0)
    }

    fn walk(&self, key: &str, at: usize) -> Option<usize> {
        along(key, at, self.places().len())
    }

    fn pointer(self: &Rc<Self>, ui: &mut Ui, at: Option<Point>) {
        let mut near = self.near.get();
        near.aim = f32::from(u8::from(at.is_some()));
        self.near.set(near);
        if let Some(at) = at {
            self.pointer.set(at);
        }
        self.wake(ui);
    }

    fn reveal(self: &Rc<Self>, ui: &mut Ui, at: usize) {
        self.turn_to(ui, at);
    }
}

impl Lasting for State {
    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        let source = next.source();
        source.shown_by.replace(Rc::downgrade(self));
        let before = self.source.replace(source.clone());
        // The same globe has shown its changes already.
        if Rc::ptr_eq(&before, &source) {
            return;
        }
        if before.theme.get() != source.theme.get() {
            self.remake(ui);
        }
        self.renew(ui);
    }
}

#[cfg(test)]
mod tests {
    use super::{Arc, Eye, Turn, dot3, is_land, land, on_ball, shorter};

    #[test]
    fn cities_are_on_land_and_seas_are_not() {
        for (name, lat, lon) in [
            ("Baku", 40.4, 49.5),
            ("Berlin", 52.5, 13.4),
            ("Nairobi", -1.3, 36.8),
            ("Denver", 39.7, -105.),
            ("Brasília", -15.8, -47.9),
            ("Alice Springs", -23.7, 133.9),
            ("Delhi", 28.6, 77.2),
        ] {
            assert!(is_land(lat, lon), "{name}");
        }
        for (name, lat, lon) in [
            ("the Atlantic", 30., -40.),
            ("the Pacific", 0., -150.),
            ("the Indian Ocean", -30., 80.),
            ("the North Pole", 90., 0.),
            ("the middle of the Mediterranean", 34., 18.),
        ] {
            assert!(!is_land(lat, lon), "{name}");
        }
    }

    #[test]
    fn about_three_tenths_of_the_ball_are_land() {
        let step = 0.04;
        let share = land(step).len() as f32 / (4. * std::f32::consts::PI / (step * step));
        assert!((0.24..0.36).contains(&share), "{share}");
    }

    #[test]
    fn the_place_that_the_eye_is_over_is_in_the_middle() {
        for (lat, lon) in [(0., 0.), (40.4, 49.9), (-33.9, 151.2), (64., -21.)] {
            let [x, y, z] = Eye::over(lat, lon).see(on_ball(f64::from(lat), f64::from(lon)));
            assert!(x.abs() < 1e-5 && y.abs() < 1e-5 && (z - 1.).abs() < 1e-5, "{x} {y} {z}");
        }
        let east = Eye::over(0., 10.).see(on_ball(0., 40.));
        let north = Eye::over(10., 0.).see(on_ball(40., 0.));
        assert!(east[0] > 0.4 && north[1] > 0.4);
    }

    #[test]
    fn a_way_starts_and_ends_at_its_places_and_is_over_the_ball_between_them() {
        let places = [(40.4, 49.9), (35.7, 139.7), (-40.4, -130.1), (90., 0.), (40.5, 50.)];
        for a in places {
            for b in places.into_iter().filter(|&b| b != a) {
                let (from, to) = (on_ball(a.0, a.1), on_ball(b.0, b.1));
                let arc = Arc::new(from, to);
                let far = |p: [f32; 3], q: [f32; 3]| (0..3).map(|i| (p[i] - q[i]).abs()).fold(0., f32::max);
                assert!(far(arc.at(0.), from) < 1e-3 && far(arc.at(1.), to) < 0.07, "{a:?} {b:?}");
                for i in 1..20 {
                    let p = arc.at(i as f32 / 20.);
                    assert!(dot3(p, p).sqrt() > 1., "{a:?} {b:?} at {i}: {p:?}");
                }
            }
        }
    }

    #[test]
    fn it_turns_to_a_place_by_the_shorter_side_and_comes_to_rest_there() {
        assert_eq!((shorter(350., 10.), shorter(10., 350.)), (20., -20.));
        for frame in [1. / 240., 1. / 60., 1. / 20.] {
            let mut turn = Turn { at: [0., 350.], speed: [0., 6.], goal: Some([30., 20.]), ..Turn::default() };
            let mut most = 0f32;
            for _ in 0..(3. / frame) as u32 {
                turn.step(frame, Some(0.));
                most = most.max(shorter(350., turn.at[1]));
            }
            assert!(turn.goal.is_none(), "{frame}: {turn:?}");
            assert!((turn.at[0] - 30.).abs() < 0.5 && shorter(turn.at[1], 20.).abs() < 0.5, "{frame}: {turn:?}");
            assert!((29. ..33.).contains(&most), "{frame}: {most}");
        }
    }

    #[test]
    fn a_globe_that_turns_stands_upright_again_after_a_throw() {
        for (spin, home) in [(6., 20.), (0., 70.)] {
            let mut turn = Turn { at: [70., 0.], home: 20., ..Turn::default() };
            for _ in 0..600 {
                turn.step(1. / 60., Some(spin));
            }
            assert!((turn.at[0] - home).abs() < 1., "{turn:?}");
        }
    }
}
