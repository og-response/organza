//! The earth as a ball of points, with places on it and the ways between them.

mod land;

use std::cell::{Cell, RefCell};
use std::f32::consts::PI;
use std::rc::{Rc, Weak};
use std::time::Duration;

use organza::{
    AccessValue, Canvas, Color, Corners, Cursor, DragEvent, DragPhase, El, FONT_SEMIBOLD, Key, Lasting, Local, Point,
    Rect, Role, Size, Slot, Ui, canvas, div, point, text,
};

use crate::callback::Callback;
use crate::effects::follow::{Moves, Spring, run};
use crate::effects::{is_shown, part};
use crate::glance::on_size;
use crate::theme::DISABLED;
use crate::value::{Given, Show};
use crate::{Theme, Value};
use land::{on_ball, points};

/// How high the globe is when the app does not size it, how much of its box the ball fills, and how high over the ball the
/// longest routes go, as a share of its radius. They stay in the box, or nearly.
const HEIGHT: f32 = 360.;
const FILLS: f32 = 0.86;
const HIGH: f32 = 0.22;
/// How fast the ball follows the hand, how fast it goes on by itself after that, and how fast it turns to a place, in
/// radians a second.
const FOLLOWS: f32 = 40.;
const GLIDES: f32 = 2.6;
const FLIES: f32 = 6.;
/// How fast marks and names come and go, and how fast the ball begins to turn by itself.
const COMES: f32 = 16.;
const SETS_OFF: f32 = 4.;
/// How far to the north and south the middle can be, and how far a key turns the ball, in degrees.
const TILT: f32 = 75.;
const STEP: f32 = 15.;
/// How far a drag goes before it is no press, how near to a place a press is one on it, and how large its mark is.
const FAR: f32 = 3.;
const NEAR: f32 = 18.;
const MARK: f32 = 4.;
/// How many rings make the light at the edge of the ball.
const RIM: usize = 18;
/// Into how many parts a route is cut, how many of them the light on it has, and how many routes it passes in a second.
const PARTS: usize = 36;
const TAIL: usize = 9;
const PACE: f32 = 0.45;
/// How long until a globe that nobody can see looks whether it is shown again.
const LOOK: Duration = Duration::from_secs(1);

/// A place on a [`Theme::globe`].
#[derive(Clone, Debug, PartialEq)]
pub struct GlobePlace {
    /// Its name, which shows when the user points at it or chooses it.
    pub name: String,
    /// How far north it is, in degrees. South of the equator it is negative.
    pub lat: f32,
    /// How far east it is, in degrees. West of Greenwich it is negative.
    pub lon: f32,
    /// The colour of its mark, if it is not that of the others.
    pub tint: Option<Color>,
}

impl GlobePlace {
    /// A place with a name, so many degrees north and east.
    pub fn new(name: impl Into<String>, lat: f32, lon: f32) -> GlobePlace {
        GlobePlace { name: name.into(), lat, lon, tint: None }
    }

    /// Gives its mark a colour.
    pub fn tint(mut self, tint: Color) -> GlobePlace {
        self.tint = Some(tint);
        self
    }
}

/// How a [`Theme::globe`] looks and moves.
#[derive(Clone, Debug, PartialEq)]
pub struct GlobeOptions {
    /// Ways through the air, each from one place to another by where they are in the list.
    pub routes: Vec<(usize, usize)>,
    /// How many degrees a second the ball turns by itself, while no place is chosen and the pointer is not on it. Light
    /// then runs along the routes too. 0 by default: it stands still, and draws no frame.
    pub turns: f32,
    /// How far north and east the middle is at first, in degrees.
    pub middle: (f32, f32),
    /// What screen readers say about the keys.
    pub help: String,
}

impl Default for GlobeOptions {
    fn default() -> Self {
        let help = "Arrow keys go from place to place, with Shift they turn the globe.".into();
        GlobeOptions { routes: Vec::new(), turns: 0., middle: (25., 10.), help }
    }
}

type Ball = [f32; 3];

fn between(a: f32, b: f32, share: f32) -> f32 {
    a + (b - a) * share
}

fn mix(a: Color, b: Color, share: f32) -> Color {
    let part = |a: f32, b: f32| between(a, b, share);
    Color { r: part(a.r, b.r), g: part(a.g, b.g), b: part(a.b, b.b), a: part(a.a, b.a) }
}

/// The same angle within half a turn from 0, in degrees.
fn wrapped(degrees: f32) -> f32 {
    (degrees + 180.).rem_euclid(360.) - 180.
}

/// The ball as it is seen from over a place.
#[derive(Clone, Copy)]
struct Sight {
    lat: (f32, f32),
    lon: (f32, f32),
}

impl Sight {
    fn over(lat: f32, lon: f32) -> Sight {
        Sight { lat: lat.to_radians().sin_cos(), lon: lon.to_radians().sin_cos() }
    }

    /// Where a point of the ball is: to the right, up, and toward the one who looks.
    fn see(&self, [x, y, z]: Ball) -> Ball {
        let ((lat_sin, lat_cos), (lon_sin, lon_cos)) = (self.lat, self.lon);
        let ahead = lon_cos * x + lon_sin * y;
        [lon_cos * y - lon_sin * x, lat_cos * z - lat_sin * ahead, lat_sin * z + lat_cos * ahead]
    }
}

/// A way over the ground from `a` to `b`, higher the longer it is.
fn route(a: Ball, b: Ball) -> [Ball; PARTS + 1] {
    let dot = |a: Ball, b: Ball| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    let angle = dot(a, b).clamp(-1., 1.).acos();
    // Between two ends of the ball every way is as short. It goes round by the side.
    let aside = if a[2].abs() < 0.9 { [0., 0., 0.03] } else { [0.03, 0., 0.] };
    let b = if PI - angle < 0.02 { [0, 1, 2].map(|k| b[k] + aside[k]) } else { b };
    let long = dot(b, b).sqrt();
    let angle = (dot(a, b) / long).clamp(-1., 1.).acos();
    std::array::from_fn(|i| {
        let t = i as f32 / PARTS as f32;
        let (p, q) = if angle < 1e-3 {
            (1. - t, t)
        } else {
            (((1. - t) * angle).sin() / angle.sin(), (t * angle).sin() / angle.sin() / long)
        };
        let high = 1. + (angle * 0.13).min(HIGH) * (t * PI).sin();
        [0, 1, 2].map(|k| (a[k] * p + b[k] * q) * high)
    })
}

/// How much of a point in the air shows: nothing of one behind the ball.
fn shows(p: Ball) -> f32 {
    if p[2] > 0. { 1. } else { part(p[0].hypot(p[1]), 0.99, 1.02) }
}

#[derive(Clone, Copy)]
struct Grab {
    from: Point,
    was: (f32, f32),
    moved: bool,
}

struct Globe {
    theme: Given<Theme>,
    options: Given<GlobeOptions>,
    places: Given<Vec<GlobePlace>>,
    at: Value<Option<usize>>,
    field: Slot,
    ball: Slot,
    tag: Slot,
    words: Slot,
    size: Cell<Size>,
    /// How far north and east the middle is, in degrees.
    lat: Cell<Spring>,
    lon: Cell<Spring>,
    quick: Cell<f32>,
    /// How fast it turns by itself, as a share of its full pace.
    pace: Cell<Spring>,
    time: Cell<f32>,
    /// The place that has the ring, and the one that has its name shown, each while it goes too.
    ring: Cell<(Option<usize>, Spring)>,
    named: Cell<(Option<usize>, Spring)>,
    pointed: Cell<Option<usize>>,
    is_over: Cell<bool>,
    grab: Cell<Option<Grab>>,
    /// The routes on the ball, which are the same from all sides.
    routes: RefCell<Vec<(usize, usize, [Ball; PARTS + 1])>>,
    moves: Moves,
    on_change: Callback<Option<usize>>,
    me: Weak<Self>,
}

impl Globe {
    fn chosen(&self) -> Option<usize> {
        self.at.get().filter(|&at| at < self.places.get().len())
    }

    fn chosen_name(&self) -> String {
        self.chosen().map_or(String::new(), |i| self.places.get()[i].name.clone())
    }

    fn radius(&self) -> f32 {
        let size = self.size.get();
        (size.w.min(size.h) / 2. * FILLS).max(1.)
    }

    fn sight(&self) -> Sight {
        Sight::over(self.lat.get().now, self.lon.get().now)
    }

    /// Where something on the ball shows in the box of the globe.
    fn on_screen(&self, p: Ball) -> Point {
        let (size, radius) = (self.size.get(), self.radius());
        point(size.w / 2. + p[0] * radius, size.h / 2. - p[1] * radius)
    }

    /// Where a place shows, and how much of it.
    fn place(&self, i: usize) -> Option<(Point, f32)> {
        let p = self.places.get().get(i).map(|place| self.sight().see(on_ball(place.lat, place.lon)))?;
        Some((self.on_screen(p), part(p[2], 0., 0.18)))
    }

    /// The place at a point of the box.
    fn place_at(&self, p: Point) -> Option<usize> {
        let far = |i: usize| {
            let (at, seen) = self.place(i)?;
            let far = (at.x - p.x).hypot(at.y - p.y);
            (seen > 0.3 && far < NEAR).then_some((i, far))
        };
        (0..self.places.get().len()).filter_map(far).min_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i)
    }

    fn find_routes(&self) {
        let (places, options) = (self.places.get(), self.options.get());
        let end = |i: usize| places.get(i).map(|place| on_ball(place.lat, place.lon));
        let routes = options.routes.iter().filter_map(|&(a, b)| Some((a, b, route(end(a)?, end(b)?))));
        self.routes.replace(routes.collect());
    }

    /// Turns the ball until a place is in the middle.
    fn go(&self, ui: &mut Ui, (lat, lon): (f32, f32), quick: f32, at_once: bool) {
        let (mut north, mut east) = (self.lat.get(), self.lon.get());
        north.aim = lat.clamp(-TILT, TILT);
        // The short way round.
        east.aim = east.now + wrapped(lon - east.now);
        if at_once {
            north.jump();
            east.jump();
        }
        self.lat.set(north);
        self.lon.set(east);
        self.quick.set(quick);
        self.start(ui);
    }

    /// Shows which place is chosen, and turns to it.
    fn show_chosen(&self, ui: &mut Ui, at_once: bool) {
        let (chosen, places) = (self.chosen(), self.places.get());
        let (mut ring, mut spring) = self.ring.get();
        if chosen.is_some() && ring != chosen {
            (ring, spring) = (chosen, Spring::at(0.));
        }
        spring.aim = f32::from(chosen.is_some());
        self.ring.set((ring, spring));
        if let Some(field) = self.field.get() {
            ui.set_access(field, |a| a.value = AccessValue::Text(self.chosen_name()));
        }
        if let Some(place) = chosen.map(|i| &places[i]) {
            // It is seen better a little below the middle or above it, with more of the ball.
            self.go(ui, (place.lat * 0.8, place.lon), FLIES, at_once);
        }
        self.show_name(ui);
        self.start(ui);
    }

    /// Shows the name of the place under the pointer, or else of the chosen one.
    fn show_name(&self, ui: &mut Ui) {
        let name = self.pointed.get().or(self.chosen());
        let (mut named, mut spring) = self.named.get();
        if name.is_some() && named != name {
            // A name that goes to another place comes anew there.
            (named, spring) = (name, Spring::at(0.));
            let (words, places) = (self.words.get(), self.places.get());
            if let (Some(words), Some(place)) = (words, name.and_then(|i| places.get(i))) {
                ui.set_text(words, &place.name);
            }
        }
        spring.aim = f32::from(name.is_some());
        self.named.set((named, spring));
        self.start(ui);
    }

    /// Whether it is to turn by itself.
    fn is_free(&self) -> bool {
        self.options.get().turns != 0. && self.chosen().is_none() && self.grab.get().is_none() && !self.is_over.get()
    }

    fn start(&self, ui: &mut Ui) {
        let (Some(field), Some(me)) = (self.field.get(), self.me.upgrade()) else { return };
        if self.size.get().w <= 0. {
            return;
        }
        run(ui, field, &self.moves, move |ui, field, secs| {
            let mut rests = true;
            let mut go = |spring: Spring, quick: f32, near: f32| {
                let mut spring = spring;
                match secs {
                    Some(secs) => spring.step(secs, quick, 1.),
                    None => spring.jump(),
                }
                rests &= spring.rests(near);
                spring
            };
            let mut pace = me.pace.get();
            pace.aim = f32::from(me.is_free());
            let pace = go(pace, SETS_OFF, 0.005);
            me.pace.set(pace);
            let quick = me.quick.get();
            me.lat.set(go(me.lat.get(), quick, 0.05));
            let mut lon = go(me.lon.get(), quick, 0.05);
            let (ring, spring) = me.ring.get();
            me.ring.set((ring, go(spring, COMES, 0.004)));
            let (named, spring) = me.named.get();
            me.named.set((named, go(spring, COMES, 0.004)));
            if let Some(secs) = secs.filter(|_| pace.now > 0.) {
                // Less than an hour of it is enough to count.
                me.time.set((me.time.get() + secs * pace.now) % 3600.);
                let by = me.options.get().turns * pace.now * secs;
                (lon.now, lon.aim) = (lon.now + by, lon.aim + by);
                let turns = (lon.now / 360.).round() * 360.;
                (lon.now, lon.aim) = (lon.now - turns, lon.aim - turns);
            }
            me.lon.set(lon);
            me.draw(ui);
            let is_there = is_shown(ui, field);
            if pace.aim > 0. && !is_there {
                me.look_later(ui);
            }
            !rests || (pace.aim > 0. && is_there)
        });
    }

    /// Goes on once the globe is shown again.
    fn look_later(&self, ui: &mut Ui) {
        let me = self.me.clone();
        if let Some(ball) = self.ball.get() {
            ui.after(ball, LOOK, move |ui, _| me.upgrade().into_iter().for_each(|me| me.start(ui)));
        }
    }

    fn draw(&self, ui: &mut Ui) {
        self.ball.get().into_iter().for_each(|ball| ui.repaint(ball));
        let (named, seen) = self.named.get();
        if let (Some(tag), Some((at, shows))) = (self.tag.get(), named.and_then(|i| self.place(i))) {
            let seen = seen.now.clamp(0., 1.);
            ui.set_paint(tag, |p| {
                p.opacity = seen * shows;
                let half = |length: f32| (length * 2.).round() / 2.;
                p.transform.translate = point(half(at.x), half(at.y - 6. - 4. * seen));
            });
        }
    }

    fn paint(&self, c: &mut Canvas) {
        let (theme, radius, sight) = (self.theme.get(), self.radius(), self.sight());
        let all = Rect::new(0., 0., c.size.w, c.size.h);
        let middle = point(c.size.w / 2., c.size.h / 2.);
        let circle = |c: &mut Canvas, at: Point, radius: f32, ink: Color| {
            let r = Rect::new(at.x - radius, at.y - radius, 2. * radius, 2. * radius);
            c.rounded_rect(r, Corners::all(radius), ink);
        };
        // The air around it, and the ball.
        c.glow(middle, radius * 1.5, theme.focus.opacity(0.5), all, Corners::all(0.));
        let body = theme.surface;
        circle(c, middle, radius, body);
        let r = Rect::new(middle.x - radius, middle.y - radius, 2. * radius, 2. * radius);
        for i in 1..=RIM {
            let width = radius * 0.13 * (i as f32 / RIM as f32).powi(2);
            c.outline(r, Corners::all(radius), width, theme.focus.opacity(0.022));
        }
        // The land, in light from the upper left.
        let ink = mix(theme.muted, theme.text, 0.35);
        let dot = radius * 0.0142;
        for &p in points() {
            let [x, y, z] = sight.see(p);
            let light = 0.3 + 0.7 * (0.62 * z + 0.5 * y - 0.45 * x).clamp(0., 1.);
            let ink = mix(body, ink, light * part(z, 0., 0.3));
            let ink = if z > 0. { ink } else { Color::TRANSPARENT };
            circle(c, self.on_screen([x, y, z]), dot * (0.55 + 0.45 * z.max(0.)), ink);
        }
        c.outline(r, Corners::all(radius), 1., mix(theme.border, theme.focus, 0.45));
        self.paint_routes(c, &theme, &sight);
        let (ring, spring) = self.ring.get();
        let places = self.places.get();
        let mark = |i: usize| places[i].tint.unwrap_or(theme.focus);
        let ringed = ring.and_then(|i| Some((self.place(i)?, places.get(i).map(|_| mark(i))?)));
        let ((at, seen), ink) = ringed.unwrap_or(((Point::default(), 0.), Color::TRANSPARENT));
        let share = spring.now.max(0.);
        circle(c, at, MARK + 9. * share, ink.opacity(0.28 * share.min(1.) * seen));
        for i in 0..places.len() {
            let Some((at, seen)) = self.place(i) else { continue };
            let grown = if ring == Some(i) { 1.5 * share } else { 0. };
            circle(c, at, MARK + 1.5 + grown, body.opacity(seen));
            circle(c, at, MARK + grown, mark(i).opacity(seen));
        }
    }

    fn paint_routes(&self, c: &mut Canvas, theme: &Theme, sight: &Sight) {
        let (chosen, moves) = (self.chosen(), self.options.get().turns != 0.);
        for (nth, (from, to, way)) in self.routes.borrow().iter().enumerate() {
            let way = way.map(|p| sight.see(p));
            // The routes of the chosen place are clear, and the others make room for them.
            let is_other = chosen.is_some_and(|i| i != *from && i != *to);
            let line = mix(theme.surface, theme.focus, if is_other { 0.25 } else { 0.65 });
            for pair in way.windows(2) {
                let seen = shows(pair[0]).min(shows(pair[1]));
                c.line(self.on_screen(pair[0]), self.on_screen(pair[1]), 1.6, line.opacity(seen));
            }
            if !moves {
                continue;
            }
            // Neighbours are not in step.
            let head = (self.time.get() * PACE + nth as f32 * 0.37).fract() * 1.3;
            let at = |i: usize| {
                let along = ((head - 0.22 * (1. - i as f32 / TAIL as f32)).clamp(0., 1.)) * PARTS as f32;
                let (whole, rest) = ((along as usize).min(PARTS - 1), along - (along as usize).min(PARTS - 1) as f32);
                [0, 1, 2].map(|k| between(way[whole][k], way[whole + 1][k], rest))
            };
            let bright = mix(theme.focus, theme.text, 0.55);
            for i in 0..TAIL {
                let (a, b, share) = (at(i), at(i + 1), (i + 1) as f32 / TAIL as f32);
                let seen = shows(a).min(shows(b)) * self.pace.get().now.clamp(0., 1.);
                let ink = mix(line, bright, share).opacity(seen);
                c.line(self.on_screen(a), self.on_screen(b), 1.6 + 1.6 * share, ink);
            }
        }
    }

    fn choose(&self, ui: &mut Ui, at: Option<usize>) {
        if self.at.put(at) {
            self.show_chosen(ui, false);
            self.at.tell(ui, &self.on_change, at);
        }
    }

    fn inside(&self, ui: &Ui, p: Point) -> Point {
        let corner = self.field.get().and_then(|field| ui.drawn_bounds(field)).unwrap_or_default();
        point(p.x - corner.x, p.y - corner.y)
    }

    fn drag(&self, ui: &mut Ui, event: DragEvent) {
        match event.phase {
            DragPhase::Start => {
                let was = (self.lat.get().now, self.lon.get().now);
                self.grab.set(Some(Grab { from: event.pos, was, moved: false }));
                // A hand on it stops it.
                self.go(ui, was, FOLLOWS, true);
            }
            DragPhase::Move => {
                let Some(mut grab) = self.grab.get() else { return };
                let (dx, dy) = (event.pos.x - grab.from.x, event.pos.y - grab.from.y);
                if !grab.moved && dx.hypot(dy) < FAR {
                    return;
                }
                grab.moved = true;
                self.grab.set(Some(grab));
                self.point_at(ui, None);
                // What is in the middle keeps up with the hand.
                let degrees = (1. / self.radius()).to_degrees();
                let (mut lat, mut lon) = (self.lat.get(), self.lon.get());
                lat.aim = (grab.was.0 + dy * degrees).clamp(-TILT, TILT);
                lon.aim = grab.was.1 - dx * degrees;
                self.lat.set(lat);
                self.lon.set(lon);
                self.start(ui);
            }
            DragPhase::End => {
                let Some(grab) = self.grab.take() else { return };
                if !grab.moved {
                    let at = self.place_at(self.inside(ui, event.pos));
                    self.choose(ui, at);
                    return self.start(ui);
                }
                // It goes on as fast as it was, and slows down.
                let (mut lat, mut lon) = (self.lat.get(), self.lon.get());
                lat.aim = (lat.now + lat.speed() / GLIDES).clamp(-TILT, TILT);
                lon.aim = lon.now + lon.speed() / GLIDES;
                self.lat.set(lat);
                self.lon.set(lon);
                self.quick.set(GLIDES);
                self.start(ui);
            }
        }
    }

    fn point_at(&self, ui: &mut Ui, place: Option<usize>) {
        if self.pointed.replace(place) != place {
            self.show_name(ui);
        }
    }

    fn key(&self, ui: &mut Ui, key: &Key) -> bool {
        if key.control || key.command || key.option {
            return false;
        }
        let (count, chosen) = (self.places.get().len(), self.chosen());
        let (lat, lon) = (self.lat.get().aim, self.lon.get().aim);
        let to = match key.name.as_str() {
            name @ ("left" | "right" | "up" | "down") if key.shift || count == 0 => {
                let (north, east) = match name {
                    "left" => (0., -STEP),
                    "right" => (0., STEP),
                    "up" => (STEP, 0.),
                    _ => (-STEP, 0.),
                };
                let mut to = self.lon.get();
                to.aim = lon + east;
                self.lon.set(to);
                let mut to = self.lat.get();
                to.aim = (lat + north).clamp(-TILT, TILT);
                self.lat.set(to);
                self.quick.set(FLIES * 2.);
                self.start(ui);
                return true;
            }
            "right" | "down" => chosen.map_or(0, |i| (i + 1) % count),
            "left" | "up" => chosen.map_or(count - 1, |i| (i + count - 1) % count),
            "home" if count > 0 => 0,
            "end" if count > 0 => count - 1,
            "escape" if chosen.is_some() => {
                self.choose(ui, None);
                return true;
            }
            _ => return false,
        };
        self.choose(ui, Some(to));
        true
    }
}

impl Lasting for Globe {
    fn fits(&self, next: &Self) -> bool {
        self.at.fits(&next.at)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.on_change.go_on(&next.on_change);
        self.theme.take(&next.theme);
        let has_others = self.places.go_on(&next.places);
        let is_another = self.options.go_on(&next.options);
        self.at.go_on(ui, self, &next.at, false);
        if has_others || is_another {
            self.find_routes();
        }
        if has_others {
            self.pointed.set(None);
            self.named.set((None, Spring::at(0.)));
            self.show_chosen(ui, false);
        }
        if let (Some(words), Some(place)) = (self.words.get(), self.named.get().0) {
            self.places.get().get(place).into_iter().for_each(|place| ui.set_text(words, &place.name));
        }
        if let Some(field) = self.field.get() {
            ui.set_access(field, |a| a.value = AccessValue::Text(self.chosen_name()));
        }
        self.draw(ui);
        self.start(ui);
    }
}

impl Show<Option<usize>> for Globe {
    fn show(&self, ui: &mut Ui, _: Option<usize>) {
        self.show_chosen(ui, false);
    }
}

impl Theme {
    /// The earth as a ball of points that the user turns, with places on it. `at` is the chosen place by where it is in
    /// `places`, or `None`: the ball turns until that place is in front, and shows its name. A press on a place chooses it,
    /// and one beside all places none. `on_change` is called with each choice of the user; give `at` a [`Value`] to choose
    /// from outside, such as from a list beside it.
    ///
    /// [`GlobeOptions`] adds routes through the air, and has the ball turn by itself while no place is chosen. If it does
    /// not, the globe draws no frame at rest. The land is drawn roughly, to look good and not to measure on.
    ///
    /// The left and right arrow keys go from place to place, with Shift the arrow keys turn the ball, and Escape chooses
    /// none. It takes the width that there is and is 360 px high unless the app sizes it. Give it an `access_label`, such
    /// as "Our offices".
    ///
    /// ```
    /// use organza_widgets::{GlobeOptions, GlobePlace, Theme, Value};
    ///
    /// let offices = [GlobePlace::new("Berlin", 52.5, 13.4), GlobePlace::new("Nairobi", -1.3, 36.8)];
    /// let options = GlobeOptions { routes: vec![(0, 1)], ..Default::default() };
    /// let at = Value::new(Some(0));
    /// let globe = Theme::light().globe(offices, &at, &options, |_, at| println!("{at:?}")).access_label("Our offices");
    /// # let _ = globe;
    /// ```
    pub fn globe(
        &self,
        places: impl IntoIterator<Item = GlobePlace>,
        at: impl Into<Value<Option<usize>>>,
        options: &GlobeOptions,
        on_change: impl FnMut(&mut Ui, Option<usize>) + 'static,
    ) -> El {
        let at = at.into();
        let globe = Rc::new_cyclic(|me| Globe {
            theme: Given::new(self.clone()),
            options: Given::new(options.clone()),
            places: Given::new(places.into_iter().collect()),
            at: at.clone(),
            field: Slot::default(),
            ball: Slot::default(),
            tag: Slot::default(),
            words: Slot::default(),
            size: Cell::default(),
            lat: Cell::new(Spring::at(options.middle.0.clamp(-TILT, TILT))),
            lon: Cell::new(Spring::at(wrapped(options.middle.1))),
            quick: Cell::new(FLIES),
            pace: Cell::default(),
            time: Cell::new(0.),
            ring: Cell::default(),
            named: Cell::default(),
            pointed: Cell::new(None),
            is_over: Cell::new(false),
            grab: Cell::new(None),
            routes: RefCell::default(),
            moves: Moves::default(),
            on_change: Callback::new(on_change),
            me: me.clone(),
        });
        at.shown_by(&globe);
        globe.find_routes();
        let shared = Local::of(&globe);
        let painted = shared.clone();
        let ball = canvas(move |c: &mut Canvas| painted.get().paint(c)).slot(&globe.ball);
        let ball = ball.access_hidden().ignore_pointer().absolute().left(0.).top(0.).size_full();
        let words = text("")
            .slot(&globe.words)
            .flex_shrink_0()
            .whitespace_nowrap()
            .px(9.)
            .py(3.)
            .rounded(self.radius)
            .bg(self.text)
            .text_color(self.surface)
            .text_size(self.text_size * 0.93)
            .font_weight(FONT_SEMIBOLD);
        // It has no size, and the name stands on it with its middle.
        let tag = div().slot(&globe.tag).access_hidden().ignore_pointer().absolute().left(0.).top(0.).w(0.).h(0.);
        let tag = tag.flex_row().items_end().justify_center().opacity(0.).child(words);
        let (keys, dragged, sized) = (shared.clone(), shared.clone(), shared.clone());
        let (moved, hovered) = (shared.clone(), shared.clone());
        div()
            .local(&shared)
            .slot(&globe.field)
            .role(Role::Group)
            .access_value(AccessValue::Text(globe.chosen_name()))
            .access_help(&*options.help)
            .relative()
            .w_full()
            .h(HEIGHT)
            .rounded(self.radius)
            .focusable()
            .focus_ring(self.focus, 2., 1.)
            .disabled_opacity(DISABLED)
            .cursor(Cursor::Grab)
            .on_drag(move |ui, _, event| dragged.get().drag(ui, event))
            .on_move(move |ui, _, _| {
                let globe = moved.get();
                if globe.grab.get().is_none() && !ui.pointer_is_finger() {
                    let at = ui.pointer().and_then(|p| globe.place_at(globe.inside(ui, p)));
                    globe.point_at(ui, at);
                }
            })
            .on_hover(move |ui, _, on| {
                let globe = hovered.get();
                globe.is_over.set(on && !ui.pointer_is_finger());
                if !on {
                    globe.point_at(ui, None);
                }
                globe.start(ui);
            })
            .on_key(move |ui, _, key| keys.get().key(ui, key))
            .child(ball)
            .child(tag)
            .child(on_size(move |ui, size| {
                let globe = sized.get();
                let is_first = globe.size.replace(size).w <= 0.;
                if is_first {
                    globe.show_chosen(ui, true);
                }
                globe.draw(ui);
                globe.start(ui);
            }))
    }
}

#[cfg(test)]
mod tests {
    use organza::{View, size};

    use super::*;
    use crate::test_support::*;

    const NAMES: [&str; 3] = ["Berlin", "Nairobi", "Sydney"];

    fn places() -> [GlobePlace; 3] {
        [
            GlobePlace::new(NAMES[0], 52.5, 13.4),
            GlobePlace::new(NAMES[1], -1.3, 36.8),
            GlobePlace::new(NAMES[2], -33.9, 151.2),
        ]
    }

    type Parts = (Film, Value<Option<usize>>, Log<Option<usize>>);

    fn film_of(options: &GlobeOptions, reduced: bool) -> Parts {
        let (at, log) = (Value::new(None), Log::default());
        let globe = Theme::light().globe(places(), &at, options, logging(&log)).access_label("Offices");
        let mut film = Film::with_motion(div().w(400.).h(400.).child(globe.h(400.)), reduced);
        film.ui.set_viewport(size(400., 400.), 1.);
        film.go(0.1);
        (film, at, log)
    }

    fn film() -> Parts {
        film_of(&GlobeOptions::default(), false)
    }

    /// The middles of the marks that are drawn in the theme's colour, large ones only.
    fn marks(film: &Film) -> Vec<Point> {
        let ink = Theme::light().focus.pack_premul();
        let is_mark = |r: [f32; 4]| r[2] > 2. * MARK - 0.1 && r[2] < 2. * MARK + 3.1 && (r[2] - r[3]).abs() < 0.01;
        let marks = film.drawn(|i| i.color == ink && is_mark(i.rect));
        marks.iter().map(|i| point(i.rect[0] + i.rect[2] / 2., i.rect[1] + i.rect[3] / 2.)).collect()
    }

    fn value(ui: &Ui) -> String {
        match ui.access_tree().into_iter().find(|n| n.label == "Offices").expect("the globe").value {
            AccessValue::Text(words) => words,
            _ => String::new(),
        }
    }

    #[test]
    fn the_ball_is_seen_from_over_its_middle() {
        let sight = Sight::over(40., 20.);
        let near = |a: Ball, b: Ball| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-5);
        assert!(near(sight.see(on_ball(40., 20.)), [0., 0., 1.]));
        assert!(sight.see(on_ball(40., 40.))[0] > 0., "the east is on the right");
        assert!(sight.see(on_ball(60., 20.))[1] > 0., "the north is above");
        assert!(sight.see(on_ball(-40., -160.))[2] < -0.99, "the other side is behind");
        assert_eq!([wrapped(190.), wrapped(-190.), wrapped(720.), wrapped(-180.)], [-170., 170., 0., -180.]);
    }

    #[test]
    fn a_route_goes_from_end_to_end_through_the_air() {
        let long = |p: Ball| p.iter().map(|x| x * x).sum::<f32>().sqrt();
        for (a, b) in [
            ((52., 13.), (-34., 151.)),
            ((10., 10.), (12., 11.)),
            ((5., 5.), (5., 5.)),
            ((90., 0.), (-90., 0.)),
            ((0., 0.), (0., 180.)),
        ] {
            let (from, to) = (on_ball(a.0, a.1), on_ball(b.0, b.1));
            let way = route(from, to);
            let near = |a: Ball, b: Ball| long([a[0] - b[0], a[1] - b[1], a[2] - b[2]]) < 0.06;
            assert!(near(way[0], from) && near(way[PARTS], to), "{a:?} {b:?} {:?} {:?}", way[0], way[PARTS]);
            assert!(way.iter().all(|p| (0.99..1.01 + HIGH).contains(&long(*p))), "{a:?} {b:?}");
        }
    }

    #[test]
    fn a_press_on_a_place_turns_to_it_and_one_beside_it_leaves_it() {
        let (mut film, at, log) = film();
        assert!(!film.ui.wants_frame(), "at rest it draws nothing");
        let first = marks(&film)[0];
        click(&mut film.ui, first);
        assert_eq!((at.get(), value(&film.ui).as_str()), (Some(0), "Berlin"));
        film.rest();
        let there = marks(&film)[0];
        assert!((there.x - 200.).abs() < 1. && there.y > 150. && there.y < 200., "{there:?}");
        click(&mut film.ui, point(20., 20.));
        film.rest();
        assert_eq!((at.get(), &*log.borrow()), (None, &vec![Some(0), None]));
        assert_eq!(value(&film.ui), "");
    }

    #[test]
    fn it_turns_with_the_hand_and_goes_on_a_little() {
        let (mut film, at, _) = film();
        let first = marks(&film)[0];
        press(&mut film.ui, point(200., 200.));
        for i in 1..=5 {
            move_to(&mut film.ui, point(200. + 8. * i as f32, 200.));
            film.go(0.03);
        }
        film.go(0.3);
        let held = marks(&film)[0];
        // Berlin is on a smaller circle than the middle.
        assert!((held.x - first.x - 24.).abs() < 3. && (held.y - first.y).abs() < 5., "{first:?} {held:?}");
        release(&mut film.ui, point(240., 200.));
        film.rest();
        assert!((marks(&film)[0].x - held.x).abs() < 3., "a hand that has stopped gives no swing");
        press(&mut film.ui, point(200., 200.));
        for i in 1..=5 {
            move_to(&mut film.ui, point(200. - 8. * i as f32, 200.));
            film.go(0.02);
        }
        let before = marks(&film)[0];
        release(&mut film.ui, point(160., 200.));
        film.rest();
        assert!(marks(&film)[0].x < before.x - 10., "it goes on as it was");
        assert_eq!(at.get(), None, "a drag is no press");
    }

    #[test]
    fn it_goes_to_a_place_the_short_way() {
        let (mut film, at, log) = film();
        at.set(&mut film.ui, Some(2));
        film.rest();
        assert_eq!(value(&film.ui), "Sydney");
        let there = marks(&film);
        assert!(there.iter().any(|p| (p.x - 200.).abs() < 1.), "{there:?}");
        assert!(log.borrow().is_empty(), "the app is not told what it did itself");
        // One that is not there is as none.
        at.set(&mut film.ui, Some(9));
        film.rest();
        assert_eq!(value(&film.ui), "");
    }

    #[test]
    fn by_itself_it_turns_until_a_place_is_chosen_or_the_pointer_is_on_it() {
        let options = GlobeOptions { turns: 20., routes: vec![(0, 1), (7, 1)], ..Default::default() };
        let (mut film, at, _) = film_of(&options, false);
        film.go(0.5);
        let from = marks(&film)[0].x;
        film.go(0.5);
        assert!(marks(&film)[0].x > from + 5. || marks(&film)[0].x < from - 5.);
        move_to(&mut film.ui, point(200., 390.));
        film.go(3.);
        assert!(!film.ui.wants_frame(), "the pointer stops it");
        move_to(&mut film.ui, point(-5., -5.));
        film.go(0.5);
        assert!(film.ui.wants_frame());
        at.set(&mut film.ui, Some(1));
        film.go(4.);
        assert!(!film.ui.wants_frame());
        let (film, ..) = film_of(&options, true);
        assert!(!film.ui.wants_frame(), "with reduced motion it stands still");
    }

    #[test]
    fn a_globe_that_is_hidden_draws_no_frames() {
        let options = GlobeOptions { turns: 20., ..Default::default() };
        let (mut film, ..) = film_of(&options, false);
        let page = child(&film.ui, film.ui.root(), 0);
        film.ui.set_style(page, |s| s.display = organza::style::Display::None);
        film.go(3.);
        assert!(!film.ui.wants_frame());
        film.ui.set_style(page, |s| s.display = organza::style::Display::Block);
        film.go(2.);
        assert!(film.ui.wants_frame(), "shown again, it goes on");
    }

    #[test]
    fn the_keys_go_from_place_to_place_and_turn_it() {
        let (mut film, at, log) = film();
        tab(&mut film.ui);
        for (name, to) in [("right", 0), ("right", 1), ("left", 0), ("left", 2), ("home", 0), ("end", 2), ("down", 0)] {
            key(&mut film.ui, name);
            assert_eq!(at.get(), Some(to), "{name}");
        }
        film.rest();
        let from = marks(&film)[0];
        film.ui.key(&Key { name: "right".into(), shift: true, ..Key::default() });
        film.rest();
        assert!(marks(&film)[0].x < from.x - 10., "the ball turned to the east");
        key(&mut film.ui, "escape");
        assert_eq!((at.get(), log.borrow().len()), (None, 8));
    }

    #[test]
    fn a_redraw_with_other_places_keeps_the_view() {
        let view = View::new(3, |&count: &usize, _: &View<usize>| {
            let options = GlobeOptions { routes: vec![(0, 1), (1, 2)], ..Default::default() };
            Theme::light()
                .globe(places().into_iter().take(count), None, &options, |_, _| {})
                .access_label("Offices")
                .h(400.)
        });
        let mut film = Film::of(div().w(400.).h(400.).child(view.el()));
        film.ui.set_viewport(size(400., 400.), 1.);
        film.rest();
        tab(&mut film.ui);
        key(&mut film.ui, "end");
        film.rest();
        assert_eq!(value(&film.ui), "Sydney");
        view.update(&mut film.ui, |count| *count = 2);
        film.rest();
        assert_eq!(value(&film.ui), "", "what is gone is not chosen");
        view.update(&mut film.ui, |count| *count = 0);
        film.rest();
        assert!(marks(&film).is_empty());
        key(&mut film.ui, "right");
        film.rest();
    }
}
