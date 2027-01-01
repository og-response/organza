//! Tiles on a grid that the user moves about and makes larger or smaller, as on a dashboard.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use organza::style::{Dimension, LengthPercentageAuto};
use organza::{
    AccessValue, Canvas, Cursor, DragEvent, DragPhase, El, FONT_SEMIBOLD, Key, Lasting, Local, NodeId, Point, Rect,
    Role, Slot, Ui, canvas, div, point, text,
};

use crate::afloat::Afloat;
use crate::board::shadow;
use crate::callback::Callback;
use crate::effects::follow::{Moves, run};
use crate::glance::on_width;
use crate::rows::{FOLLOW, HOLD, is_near_edge, scroll_by_finger, scroll_near_edges};
use crate::theme::DISABLED;
use crate::value::{Given, Show};
use crate::{Theme, Value};

/// The height of the head of a tile, and the room beside and under what is on it.
const HEAD: f32 = 36.;
const INSET: f32 = 14.;
/// The side of the corner by which a tile is made larger.
const CORNER: f32 = 22.;
/// How far a press moves before it lifts something, or scrolls.
const START: f32 = 4.;
/// How far a finger may slip in a tap, as everywhere else. One that goes further scrolls.
const SLIP: f32 = 8.;
/// The most rows of a tile, and the size of one that has no place yet.
const TALLEST: usize = 100;
const NEW: (usize, usize) = (4, 3);

/// Where a tile of [`Theme::tiles`] is on the grid, and how many of its columns and rows it takes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TilePlace {
    /// The first column, counted from 0.
    pub column: usize,
    /// The first row, counted from 0. Tiles have no free rows over them, so a smaller one may do.
    pub row: usize,
    /// How many columns it is wide.
    pub columns: usize,
    /// How many rows it is high.
    pub rows: usize,
}

impl TilePlace {
    /// A place at `column` and `row`, so many `columns` wide and `rows` high.
    pub const fn new(column: usize, row: usize, columns: usize, rows: usize) -> TilePlace {
        TilePlace { column, row, columns, rows }
    }

    fn below(&self) -> usize {
        self.row + self.rows
    }

    fn shares_a_column_with(&self, other: &TilePlace) -> bool {
        self.column < other.column + other.columns && other.column < self.column + self.columns
    }
}

/// A tile of [`Theme::tiles`].
pub struct Tile {
    name: String,
    child: El,
    beside: Option<El>,
    least: (usize, usize),
}

impl Tile {
    /// A tile with `child` on it under its `name`. The child has the whole width, and all of the height with
    /// [`El::flex_1`]. A page that is drawn again knows a tile by its name: give each one of its own.
    pub fn new(name: impl Into<String>, child: impl Into<El>) -> Tile {
        Tile { name: name.into(), child: child.into(), beside: None, least: (2, 2) }
    }

    /// Puts `el` at the right of the name, such as a number or a button.
    pub fn beside(mut self, el: impl Into<El>) -> Tile {
        self.beside = Some(el.into());
        self
    }

    /// The least columns and rows that the user can make it, 2 and 2 by default.
    pub fn least(mut self, columns: usize, rows: usize) -> Tile {
        self.least = (columns.max(1), rows.clamp(1, TALLEST));
        self
    }
}

/// The grid of [`Theme::tiles`] and its words, to be said in the language of the app.
#[derive(Clone, Debug, PartialEq)]
pub struct TileOptions {
    /// How many columns the grid has, 12 by default.
    pub columns: usize,
    /// The least width of a column, 40 by default. Columns share a wider grid.
    pub width: f32,
    /// The height of a row, 56 by default.
    pub height: f32,
    /// The room between two tiles, 12 by default.
    pub gap: f32,
    /// The word in "Column 2".
    pub column: String,
    /// The word in "row 1".
    pub row: String,
    /// The word in "4 by 3", for the columns and the rows of a tile.
    pub by: String,
    /// What a screen reader says before the place of a tile that is lifted: "Lifted".
    pub lifted: String,
    /// How to move a tile, for screen readers: "Press Space to lift it, the arrow keys to move it" and so on.
    pub help: String,
}

impl Default for TileOptions {
    fn default() -> TileOptions {
        TileOptions {
            columns: 12,
            width: 40.,
            height: 56.,
            gap: 12.,
            column: "Column".into(),
            row: "row".into(),
            by: "by".into(),
            lifted: "Lifted".into(),
            help: "Press Space to lift it, the arrow keys to move it, with Shift to change its size, Space to put it \
                   down and Escape to put it back"
                .into(),
        }
    }
}

/// Which half of a drag it is: the tile goes with the hand, or its lower right corner does.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Part {
    Whole,
    Corner,
}

/// Has the places of tiles fall up, in the order given, as far as those before them let them. `order` has each once.
fn fall(places: &mut [TilePlace], order: &[usize], columns: usize) {
    let mut taken = vec![0; columns];
    for &i in order {
        let place = &mut places[i];
        let under = &mut taken[place.column..place.column + place.columns];
        place.row = under.iter().copied().max().unwrap_or(0);
        under.fill(place.below());
    }
}

/// The tiles from the top down, and those of one row from the left.
fn reading(places: &[TilePlace]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..places.len()).collect();
    order.sort_by_key(|&i| (places[i].row, places[i].column));
    order
}

/// A place on a grid of so many columns, of at least a size.
fn within(place: TilePlace, least: (usize, usize), columns: usize) -> TilePlace {
    let wide = place.columns.max(least.0).clamp(1, columns);
    let rows = place.rows.max(least.1).clamp(1, TALLEST);
    TilePlace { column: place.column.min(columns - wide), row: place.row, columns: wide, rows }
}

/// Gives each tile a place on the grid where no other one is. A tile without one comes at the end.
fn tidy(mut places: Vec<TilePlace>, least: &[(usize, usize)], columns: usize) -> Vec<TilePlace> {
    places.resize(least.len(), TilePlace::new(0, usize::MAX, NEW.0, NEW.1));
    for (place, &least) in places.iter_mut().zip(least) {
        *place = within(*place, least, columns);
    }
    let order = reading(&places);
    fall(&mut places, &order, columns);
    places
}

/// The places when tile `held` of the tidy `from` wants to be at `want`. The others make room.
fn arranged(from: &[TilePlace], held: usize, want: TilePlace, part: Part, columns: usize) -> Vec<TilePlace> {
    let mut places = from.to_vec();
    let mut others = reading(from);
    others.retain(|&i| i != held);
    if part == Part::Whole {
        fall(&mut places, &others, columns);
    }
    // It goes under those whose middle its upper edge is past. While it grows, it stays under those that it was under.
    let is_over = |other: &TilePlace| match part {
        Part::Whole if other.shares_a_column_with(&want) => 2 * other.row + other.rows <= 2 * want.row,
        Part::Whole => other.row < want.row,
        Part::Corner => other.below() <= want.row,
    };
    let (mut order, rest): (Vec<usize>, Vec<usize>) = others.into_iter().partition(|&i| is_over(&places[i]));
    order.push(held);
    order.extend(rest);
    places[held] = want;
    fall(&mut places, &order, columns);
    places
}

/// The one of `boxes` that an arrow key goes to from the one at `from`: the nearest one on that side, and rather one
/// straight ahead.
pub(crate) fn toward(boxes: &[Rect], from: usize, key: &str) -> Option<usize> {
    let at = boxes.get(from)?.center();
    let (x, y) = match key {
        "left" => (-1., 0.),
        "right" => (1., 0.),
        "up" => (0., -1.),
        "down" => (0., 1.),
        _ => return None,
    };
    let own = boxes[from];
    let apart = |a: f32, wide: f32, b: f32, other: f32| (b - a - wide).max(a - b - other).max(0.);
    let far = |b: &Rect| {
        let (dx, dy) = (b.center().x - at.x, b.center().y - at.y);
        let ahead = dx * x + dy * y;
        // One that is as far across as this one is straight ahead, however wide it is.
        let aside = if y == 0. { apart(own.y, own.h, b.y, b.h) } else { apart(own.x, own.w, b.x, b.w) };
        (ahead > 1.).then(|| ahead + 3. * aside + 0.1 * (dx * y + dy * x).abs())
    };
    let reached = boxes.iter().enumerate().filter_map(|(i, b)| Some((i, far(b)?)));
    reached.min_by(|a, b| a.1.total_cmp(&b.1)).map(|(i, _)| i)
}

struct Piece {
    /// What a redrawn grid knows it by: its name, and which one of that name it is.
    key: String,
    least: (usize, usize),
    float: Afloat,
}

/// Where the hand holds a tile: how far from the corner that it moves, and where the hand is.
#[derive(Clone, Copy)]
struct Hand {
    part: Part,
    grab: Point,
    at: Point,
}

/// The tile that is lifted.
struct Lift {
    key: String,
    /// Where all tiles were before, and where they are for its next step. The keys go step by step.
    before: Vec<TilePlace>,
    from: Vec<TilePlace>,
    /// Where it should go.
    want: TilePlace,
    /// None for the keyboard.
    hand: Option<Hand>,
}

struct Grid {
    theme: Given<Theme>,
    options: Given<TileOptions>,
    pieces: RefCell<Vec<Rc<Piece>>>,
    value: Value<Vec<TilePlace>>,
    field: Slot,
    hole: Slot,
    width: Cell<f32>,
    /// The tiles as they are shown, with the lifted one where it would go.
    now: RefCell<Vec<TilePlace>>,
    lift: RefCell<Option<Lift>>,
    /// The tile, the part and the place of a press that has not moved far yet.
    pressed: RefCell<Option<(String, Part, Point)>>,
    /// Where a finger came down on what is beside a name, and where one that scrolls was last.
    beside: Cell<Option<Point>>,
    scrolls: Cell<Option<Point>>,
    /// The tile that Tab goes to.
    current: RefCell<String>,
    /// Whether it looks after the edges of what it scrolls in.
    follows: Cell<bool>,
    moves: Moves,
    on_change: Callback<Vec<TilePlace>>,
    me: Weak<Self>,
}

impl TileOptions {
    fn count(&self) -> usize {
        self.columns.max(1)
    }

    fn least_width(&self) -> f32 {
        let count = self.count() as f32;
        (count * (self.width.max(0.) + self.gap) - self.gap).max(0.)
    }
}

impl Grid {
    fn piece(&self, key: &str) -> Option<(usize, Rc<Piece>)> {
        let pieces = self.pieces.borrow();
        pieces.iter().position(|piece| piece.key == key).map(|i| (i, pieces[i].clone()))
    }

    fn tidy(&self, places: Vec<TilePlace>) -> Vec<TilePlace> {
        let least: Vec<_> = self.pieces.borrow().iter().map(|piece| piece.least).collect();
        tidy(places, &least, self.options.get().count())
    }

    /// How far it is from one column to the next one, and from one row to the next one.
    fn steps(&self) -> (f32, f32) {
        let options = self.options.get();
        let wide = self.width.get().max(options.least_width());
        ((wide + options.gap) / options.count() as f32, options.height + options.gap)
    }

    fn rect(&self, place: TilePlace) -> Rect {
        let (gap, (x, y)) = (self.options.get().gap, self.steps());
        let [column, row, columns, rows] = [place.column, place.row, place.columns, place.rows].map(|n| n as f32);
        Rect::new(column * x, row * y, columns * x - gap, rows * y - gap)
    }

    /// Which part of the tile is in a hand.
    fn held(&self, key: &str) -> Option<Part> {
        let lift = self.lift.borrow();
        lift.as_ref().filter(|lift| lift.key == key).and_then(|lift| lift.hand).map(|hand| hand.part)
    }

    /// Gives each tile its place. They go there on their own, or at once.
    fn arrange(&self, ui: &mut Ui, at_once: bool) {
        let Some(field) = self.field.get().filter(|_| self.width.get() > 0.) else { return };
        let mut tallest = 0f32;
        for (piece, &place) in self.pieces.borrow().iter().zip(&*self.now.borrow()) {
            let home = self.rect(place);
            tallest = tallest.max(home.y + home.h);
            piece.float.aim(ui, home, at_once);
        }
        ui.set_style(field, |s| s.min_size.height = LengthPercentageAuto::Length(tallest));
        self.show_hole(ui);
        self.start(ui);
    }

    fn start(&self, ui: &mut Ui) {
        if let (Some(field), Some(me)) = (self.field.get(), self.me.upgrade()) {
            run(ui, field, &self.moves, move |ui, _, secs| me.step(ui, secs));
        }
    }

    fn step(&self, ui: &mut Ui, secs: Option<f32>) -> bool {
        let mut rests = true;
        for piece in &*self.pieces.borrow() {
            rests &= piece.float.step(ui, secs, shadow);
        }
        !rests
    }

    /// Shows where the lifted tile would go.
    fn show_hole(&self, ui: &mut Ui) {
        let Some(hole) = self.hole.get() else { return };
        let lifted = self.lift.borrow().as_ref().and_then(|lift| self.piece(&lift.key));
        let home = lifted.and_then(|(_, piece)| piece.float.home());
        ui.set_opacity(hole, if home.is_some() { 1. } else { 0. });
        // Without a tile it is nowhere, or a view around would scroll as far as the last place was.
        let home = home.unwrap_or_default();
        ui.set_style(hole, |s| {
            s.inset.left = LengthPercentageAuto::Length(home.x);
            s.inset.top = LengthPercentageAuto::Length(home.y);
            (s.size.width, s.size.height) = (Dimension::Length(home.w), Dimension::Length(home.h));
        });
    }

    /// Says where each tile is, for screen readers.
    fn say(&self, ui: &mut Ui) {
        let options = self.options.get();
        for (piece, &place) in self.pieces.borrow().iter().zip(&*self.now.borrow()) {
            let is_lifted = self.lift.borrow().as_ref().is_some_and(|lift| lift.key == piece.key);
            if let Some(node) = piece.float.node.get() {
                ui.set_access(node, |a| a.value = AccessValue::Text(place_words(&options, place, is_lifted)));
            }
        }
    }

    /// Makes the tile `key` the one that Tab goes to.
    fn make_current(&self, ui: &mut Ui, key: &str) {
        self.current.replace(key.to_string());
        for piece in &*self.pieces.borrow() {
            if let Some(node) = piece.float.node.get() {
                ui.set_tab_index(node, if piece.key == key { 0 } else { -1 });
            }
        }
    }

    /// Forgets which tile is lifted. It sinks where it is.
    fn forget_lift(&self) -> Option<Lift> {
        let lift = self.lift.take()?;
        if let Some((_, piece)) = self.piece(&lift.key) {
            piece.float.let_go();
        }
        Some(lift)
    }

    fn lift(&self, ui: &mut Ui, key: &str, hand: Option<Hand>) {
        let Some((i, piece)) = self.piece(key).filter(|_| self.lift.borrow().is_none()) else { return };
        let from = self.now.borrow().clone();
        let want = from[i];
        self.lift.replace(Some(Lift { key: key.to_string(), before: from.clone(), from, want, hand }));
        piece.float.lift(true);
        self.show_hole(ui);
        self.say(ui);
        self.start(ui);
    }

    /// Puts the lifted tile down where it would go, or all where they were before.
    fn put_down(&self, ui: &mut Ui, stays: bool) {
        let Some(lift) = self.forget_lift() else { return };
        if !stays {
            self.now.replace(lift.before);
        }
        self.arrange(ui, false);
        self.say(ui);
        let now = self.now.borrow().clone();
        // Places that were not tidy stay as they are until something moves.
        if self.tidy(self.value.get()) != now && self.value.put(now.clone()) {
            self.value.tell(ui, &self.on_change, now);
        }
    }

    /// Puts the tile down that the keyboard has lifted, as the focus goes elsewhere.
    fn leave(&self, ui: &mut Ui, key: &str) {
        if self.lift.borrow().as_ref().is_some_and(|lift| lift.key == key && lift.hand.is_none()) {
            self.put_down(ui, true);
        }
    }

    /// Where all tiles would be if the lifted one were to go to `want`.
    fn with(&self, want: TilePlace, part: Part) -> Option<(usize, TilePlace, Vec<TilePlace>)> {
        let lift = self.lift.borrow();
        let lift = lift.as_ref()?;
        let (i, piece) = self.piece(&lift.key)?;
        let count = self.options.get().count();
        let want = within(want, piece.least, count);
        Some((i, want, arranged(&lift.from, i, want, part, count)))
    }

    fn show_places(&self, ui: &mut Ui, places: Vec<TilePlace>) {
        if *self.now.borrow() != places {
            self.now.replace(places);
            self.arrange(ui, false);
            self.say(ui);
        }
    }

    fn drag(&self, ui: &mut Ui, node: NodeId, key: &str, part: Part, event: DragEvent) {
        match event.phase {
            DragPhase::Start => {
                self.scrolls.set(None);
                self.make_current(ui, key);
                // A tile that the keyboard has lifted is put down by a press.
                self.put_down(ui, true);
                self.pressed.replace(Some((key.to_string(), part, event.pos)));
                if ui.pointer_is_finger() {
                    let me = self.me.clone();
                    ui.after(node, HOLD, move |ui, _| me.upgrade().into_iter().for_each(|me| me.grab(ui)));
                }
            }
            DragPhase::Move => {
                if self.scroll(ui, event.pos) {
                    return;
                }
                let from = self.pressed.borrow().as_ref().map(|(.., from)| *from);
                if let Some(from) = from.filter(|&from| is_far(ui, from, event.pos)) {
                    if ui.pointer_is_finger() {
                        ui.stop_timer(node);
                        self.pressed.take();
                        self.scrolls.set(Some(from));
                        self.scroll(ui, event.pos);
                        return;
                    }
                    self.grab(ui);
                }
                self.follow(ui, Some(event.pos));
            }
            DragPhase::End => {
                ui.stop_timer(node);
                self.pressed.take();
                if self.held(key).is_some() {
                    self.follow(ui, Some(event.pos));
                    self.put_down(ui, true);
                }
            }
        }
    }

    /// The hand takes the tile that it came down on.
    fn grab(&self, ui: &mut Ui) {
        let Some((key, part, from)) = self.pressed.take() else { return };
        if let Some(b) = self.piece(&key).and_then(|(_, piece)| ui.drawn_bounds(piece.float.node.get()?)) {
            let corner = if part == Part::Whole { point(b.x, b.y) } else { point(b.x + b.w, b.y + b.h) };
            let grab = point(from.x - corner.x, from.y - corner.y);
            self.lift(ui, &key, Some(Hand { part, grab, at: from }));
        }
    }

    /// A press on what is beside a name takes no tile with it. A finger scrolls from there too, and presses nothing
    /// then.
    fn drag_beside(&self, ui: &mut Ui, event: DragEvent) {
        match event.phase {
            DragPhase::Start => {
                self.scrolls.set(None);
                self.beside.set(ui.pointer_is_finger().then_some(event.pos));
            }
            DragPhase::Move => {
                if !self.scroll(ui, event.pos)
                    && let Some(from) = self.beside.get().filter(|&from| is_far(ui, from, event.pos))
                {
                    ui.cancel_click();
                    self.scrolls.set(Some(from));
                    self.scroll(ui, event.pos);
                }
            }
            DragPhase::End => {}
        }
    }

    /// Has the page go with a finger that scrolls. Returns whether there is one.
    fn scroll(&self, ui: &mut Ui, to: Point) -> bool {
        let Some(last) = self.scrolls.get() else { return false };
        self.scrolls.set(Some(to));
        let by = point(to.x - last.x, to.y - last.y);
        self.field.get().into_iter().for_each(|field| scroll_by_finger(ui, field, by));
        true
    }

    /// Takes the tile in the hand to `pos`, or to where the hand is after the page has scrolled.
    fn follow(&self, ui: &mut Ui, pos: Option<Point>) {
        let held = match &mut *self.lift.borrow_mut() {
            Some(Lift { key, hand: Some(hand), want, .. }) => {
                hand.at = pos.unwrap_or(hand.at);
                Some((key.clone(), *hand, *want))
            }
            _ => None,
        };
        let Some((key, Hand { part, grab, at }, want)) = held else { return };
        let Some((_, piece)) = self.piece(&key) else { return };
        let Some((field, bounds)) = self.field.get().and_then(|field| Some((field, ui.drawn_bounds(field)?))) else {
            return;
        };
        let (dx, dy) = self.steps();
        let gap = self.options.get().gap;
        let corner = point(at.x - bounds.x - grab.x, at.y - bounds.y - grab.y);
        let want = match part {
            Part::Whole => {
                piece.float.hold_at(corner);
                TilePlace { column: steps(corner.x, dx), row: steps(corner.y, dy), ..want }
            }
            Part::Corner => {
                let home = piece.float.home().unwrap_or_default();
                let least = self.rect(TilePlace::new(0, 0, piece.least.0, piece.least.1));
                let most = self.steps().0 * self.options.get().count() as f32 - gap - home.x;
                let w = (corner.x - home.x).min(most).max(least.w);
                let h = (corner.y - home.y).max(least.h);
                piece.float.hold_size(w, h);
                let columns = steps(w + gap, dx).min(self.options.get().count() - want.column);
                TilePlace { columns, rows: steps(h + gap, dy), ..want }
            }
        };
        if let Some((_, want, places)) = self.with(want, part) {
            if part == Part::Corner {
                self.lift.borrow_mut().iter_mut().for_each(|lift| lift.want = want);
            }
            self.show_places(ui, places);
        }
        self.start(ui);
        if is_near_edge(ui, field, at) && !self.follows.replace(true) {
            let me = self.me.clone();
            ui.after(field, FOLLOW, move |ui, field| {
                let Some(me) = me.upgrade() else { return };
                me.follows.set(false);
                let at = me.lift.borrow().as_ref().and_then(|lift| lift.hand).map(|hand| hand.at);
                if at.is_some_and(|at| scroll_near_edges(ui, field, at)) {
                    me.follow(ui, None);
                }
            });
        }
    }

    /// Moves the lifted tile as an arrow key says, or changes its size. A step up or down goes past the next tile.
    fn nudge(&self, ui: &mut Ui, key: &str, sizes: bool) {
        let Some(want) = self.lift.borrow().as_ref().map(|lift| lift.want) else { return };
        let (dx, dy) = match key {
            "left" => (-1, 0),
            "right" => (1, 0),
            "up" => (0, -1),
            _ => (0, 1),
        };
        let part = if sizes { Part::Corner } else { Part::Whole };
        let last = self.now.borrow().iter().map(TilePlace::below).max().unwrap_or(0);
        for step in 1..=last + 1 {
            let by = |at: usize, by: isize| at.saturating_add_signed(by * step as isize);
            let next = match part {
                Part::Whole => TilePlace { column: by(want.column, dx), row: by(want.row, dy), ..want },
                Part::Corner => TilePlace {
                    columns: by(want.columns, dx).min(self.options.get().count() - want.column),
                    rows: by(want.rows, dy),
                    ..want
                },
            };
            let Some((i, _, places)) = self.with(next, part) else { return };
            if *self.now.borrow() != places {
                let want = places[i];
                self.lift.borrow_mut().iter_mut().for_each(|lift| {
                    lift.want = want;
                    // A tile grows from the place that it has now.
                    lift.from.clone_from(&places);
                });
                return self.show_places(ui, places);
            }
            if part == Part::Corner || dy == 0 || next.row == 0 {
                return;
            }
        }
    }

    fn key(&self, ui: &mut Ui, key: &Key) -> bool {
        let current = self.current.borrow().clone();
        let Some((i, piece)) = self.piece(&current) else { return false };
        // The keys of a field on a tile are for that alone.
        if ui.focused().is_none() || ui.focused() != piece.float.node.get() || key.control || key.command || key.option
        {
            return false;
        }
        let is_lifted = self.lift.borrow().is_some();
        let to = match key.name.as_str() {
            "space" => {
                if is_lifted {
                    self.put_down(ui, true)
                } else {
                    self.lift(ui, &current, None);
                    // A press may have given it the focus. From now on the focus shows, and its end is heard of.
                    piece.float.node.get().into_iter().for_each(|node| ui.focus_visible(node));
                }
                return true;
            }
            "enter" | "escape" if is_lifted => {
                self.put_down(ui, key.name == "enter");
                return true;
            }
            name @ ("left" | "right" | "up" | "down") => {
                if is_lifted {
                    self.nudge(ui, name, key.shift);
                    ui.layout();
                    piece.float.node.get().into_iter().for_each(|node| ui.reveal(node));
                    return true;
                }
                let boxes: Vec<Rect> = self.now.borrow().iter().map(|&place| self.rect(place)).collect();
                toward(&boxes, i, name)
            }
            "home" if !is_lifted => reading(&self.now.borrow()).first().copied(),
            "end" if !is_lifted => reading(&self.now.borrow()).last().copied(),
            _ => return false,
        };
        let next = to.map(|to| self.pieces.borrow()[to].clone());
        if let Some(next) = next {
            self.make_current(ui, &next.key);
            next.float.node.get().into_iter().for_each(|node| ui.focus_visible(node));
        }
        true
    }
}

/// Whether a press has moved so far that it is no click.
pub(crate) fn is_far(ui: &Ui, from: Point, to: Point) -> bool {
    (to.x - from.x).hypot(to.y - from.y) > if ui.pointer_is_finger() { SLIP } else { START }
}

/// The nearest whole number of steps in `length`, and none under 0.
fn steps(length: f32, step: f32) -> usize {
    (length / step.max(1.)).round().max(0.) as usize
}

/// The place of a tile in words: "Column 1, row 3, 4 by 2".
fn place_words(options: &TileOptions, place: TilePlace, is_lifted: bool) -> String {
    let lifted = if is_lifted { format!("{}, ", options.lifted) } else { String::new() };
    let (column, row) = (place.column + 1, place.row + 1);
    let size = format!("{} {} {}", place.columns, options.by, place.rows);
    format!("{lifted}{} {column}, {} {row}, {size}", options.column, options.row)
}

/// The tile that Tab goes to at first.
fn first(places: &[TilePlace], pieces: &[Rc<Piece>]) -> String {
    reading(places).first().map(|&i| pieces[i].key.clone()).unwrap_or_default()
}

impl Lasting for Grid {
    fn fits(&self, next: &Self) -> bool {
        self.value.fits(&next.value)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.on_change.go_on(&next.on_change);
        let old = self.pieces.replace(next.pieces.take());
        for piece in &*self.pieces.borrow() {
            if let Some(was) = old.iter().find(|was| was.key == piece.key) {
                piece.float.take(&was.float);
            }
        }
        let keys = |pieces: &[Rc<Piece>]| pieces.iter().map(|p| (p.key.clone(), p.least)).collect::<Vec<_>>();
        let has_others = keys(&old) != keys(&self.pieces.borrow());
        self.theme.take(&next.theme);
        let is_another_grid = self.options.go_on(&next.options);
        self.value.go_on(ui, self, &next.value, false);
        if has_others || is_another_grid {
            // What is lifted is one of the tiles that were.
            self.forget_lift();
            let places = self.tidy(self.value.get());
            self.now.replace(places);
            // The new nodes are where their description says.
            self.pieces.borrow().iter().for_each(|piece| piece.float.draw_again());
        }
        let current = self.current.borrow().clone();
        let is_there = self.piece(&current).is_some();
        let current = if is_there { current } else { first(&self.now.borrow(), &self.pieces.borrow()) };
        self.make_current(ui, &current);
        self.say(ui);
        if has_others || is_another_grid {
            self.arrange(ui, false);
        }
    }
}

impl Show<Vec<TilePlace>> for Grid {
    fn show(&self, ui: &mut Ui, places: Vec<TilePlace>) {
        self.forget_lift();
        self.now.replace(self.tidy(places));
        self.arrange(ui, false);
        self.say(ui);
    }
}

impl Theme {
    /// Tiles on a grid, such as the parts of a dashboard, that the user arranges. `places` says where each of `tiles` is
    /// and how large: give it a [`Value`] to move them from outside. A tile is moved by its head and made larger or
    /// smaller by its lower right corner. The others make room, and all of them lie as high as they can. When a tile is
    /// put down, `on_change` is called with the new places. A tile without a place comes at the end. A finger scrolls
    /// the page, and takes a tile once it has rested on its head or its corner for a moment.
    ///
    /// The grid is one stop of Tab. The arrow keys go from tile to tile, Space lifts one, the arrow keys move it then and
    /// with Shift change its size, Space puts it down and Escape puts it back. The grid is as wide as its parent, and as
    /// high as its tiles: put it in a view that scrolls when that may be too small for it. A narrow window can have other
    /// places on a grid of fewer [`TileOptions::columns`].
    ///
    /// ```
    /// use organza::text;
    /// use organza_widgets::{Theme, Tile, TileOptions, TilePlace};
    ///
    /// let tiles = [Tile::new("Orders", text("128")), Tile::new("Map", text("Lisbon")).least(3, 3)];
    /// let places = vec![TilePlace::new(0, 0, 4, 2), TilePlace::new(4, 0, 8, 4)];
    /// let grid = Theme::light().tiles(tiles, places, &TileOptions::default(), |_, places| {
    ///     println!("{places:?}");
    /// });
    /// # let _ = grid;
    /// ```
    pub fn tiles(
        &self,
        tiles: impl IntoIterator<Item = Tile>,
        places: impl Into<Value<Vec<TilePlace>>>,
        options: &TileOptions,
        on_change: impl FnMut(&mut Ui, Vec<TilePlace>) + 'static,
    ) -> El {
        let value = places.into();
        let mut pieces: Vec<Rc<Piece>> = Vec::new();
        let mut contents: Vec<(String, El, Option<El>)> = Vec::new();
        for Tile { name, child, beside, least } in tiles {
            let nth = contents.iter().filter(|(other, ..)| *other == name).count();
            pieces.push(Rc::new(Piece {
                key: if nth == 0 { name.clone() } else { format!("{name}\n{nth}") },
                least,
                float: Afloat::default(),
            }));
            contents.push((name, child, beside));
        }
        let least: Vec<_> = pieces.iter().map(|piece| piece.least).collect();
        let now = tidy(value.get(), &least, options.count());
        let current = first(&now, &pieces);
        let grid = Rc::new_cyclic(|me| Grid {
            theme: Given::new(self.clone()),
            options: Given::new(options.clone()),
            pieces: RefCell::new(pieces.clone()),
            value: value.clone(),
            field: Slot::default(),
            hole: Slot::default(),
            width: Cell::new(0.),
            now: RefCell::new(now.clone()),
            lift: RefCell::default(),
            pressed: RefCell::default(),
            beside: Cell::new(None),
            scrolls: Cell::new(None),
            current: RefCell::new(current.clone()),
            follows: Cell::new(false),
            moves: Moves::default(),
            on_change: Callback::new(on_change),
            me: me.clone(),
        });
        value.shown_by(&grid);
        let shared = Local::of(&grid);
        let (keys, widened) = (shared.clone(), shared.clone());
        let hole = div()
            .slot(&grid.hole)
            .access_hidden()
            .ignore_pointer()
            .absolute()
            .left(0.)
            .top(0.)
            .w(0.)
            .h(0.)
            .rounded(self.radius + 6.)
            .border(1.5)
            .border_color(self.focus.opacity(0.45))
            .bg(self.focus.opacity(0.08))
            .opacity(0.);
        let nodes = pieces.iter().zip(contents).zip(&now).map(|((piece, (name, child, beside)), &place)| {
            self.tile(&shared, piece, &name, child, beside)
                .access_label(name)
                .access_value(AccessValue::Text(place_words(options, place, false)))
                .access_help(&*options.help)
                .tab_index(if piece.key == current { 0 } else { -1 })
        });
        let nodes: Vec<El> = nodes.collect();
        div()
            .local(&shared)
            .slot(&grid.field)
            .role(Role::List)
            .relative()
            .w_full()
            .min_w(options.least_width())
            .text_size(self.text_size)
            .text_color(self.text)
            .disabled_opacity(DISABLED)
            .on_key(move |ui, _, key| keys.get().key(ui, key))
            .child(hole)
            .children(nodes)
            .child(on_width(move |ui, width| {
                let grid = widened.get();
                grid.width.set(width);
                grid.arrange(ui, true);
            }))
    }

    fn tile(&self, shared: &Local<Rc<Grid>>, piece: &Piece, name: &str, child: El, beside: Option<El>) -> El {
        let drag = |part: Part| {
            let (grid, key) = (shared.clone(), piece.key.clone());
            move |ui: &mut Ui, node, event| grid.get().drag(ui, node, &key, part, event)
        };
        let (left, scrolled) = ((shared.clone(), piece.key.clone()), shared.clone());
        let beside = beside.map(|el| {
            let place = div().flex_shrink_0().py(6.).child(el);
            place.on_drag(move |ui, _, event| scrolled.get().drag_beside(ui, event))
        });
        let head = div()
            .flex_shrink_0()
            .min_h(HEAD)
            .px(INSET)
            .flex_row()
            .items_center()
            .gap(8.)
            .cursor(Cursor::Grab)
            .on_drag(drag(Part::Whole))
            .child(text(name).flex_1().min_w_0().truncate().font_weight(FONT_SEMIBOLD))
            .children(beside);
        let body = div().flex_1().min_h_0().overflow_hidden().flex_col().pt(4.).px(INSET).pb(INSET).child(child);
        let ink = self.muted.opacity(0.6);
        let corner = canvas(move |c: &mut Canvas| {
            // A quarter of a ring, along the corner of the tile.
            c.arc(point(c.size.w - 13., c.size.h - 13.), 7., 1.75, 1.22, 2., ink);
        });
        let corner = corner
            .access_hidden()
            .absolute()
            .right(0.)
            .bottom(0.)
            .size(CORNER)
            .cursor(Cursor::ResizeNwse)
            .on_drag(drag(Part::Corner));
        div()
            .key(&*piece.key)
            .slot(&piece.float.node)
            .role(Role::ListItem)
            .absolute()
            .left(0.)
            .top(0.)
            .flex_col()
            .rounded(self.radius + 6.)
            .border(1.)
            .border_color(self.edge().opacity(0.7))
            .bg(self.surface)
            .shadows(shadow(0.))
            .focusable()
            .focus_ring(self.focus, 2., 1.)
            .on_focus_visible(move |ui, _, on| {
                if !on {
                    left.0.get().leave(ui, &left.1);
                }
            })
            .child(head)
            .child(body)
            .child(corner)
    }
}

#[cfg(test)]
mod tests {
    use organza::View;

    use super::*;
    use crate::test_support::*;

    fn place(column: usize, row: usize, columns: usize, rows: usize) -> TilePlace {
        TilePlace::new(column, row, columns, rows)
    }

    /// Two beside each other, and a wide one under them.
    fn places() -> Vec<TilePlace> {
        vec![place(0, 0, 2, 2), place(2, 0, 2, 4), place(0, 4, 4, 2)]
    }

    const NAMES: [&str; 3] = ["Orders", "Map", "Week"];

    /// On a page of 400 px a column is 92 px wide, 100 px from the next one, and so is a row high.
    fn options() -> TileOptions {
        TileOptions { columns: 4, width: 20., height: 42., gap: 8., ..Default::default() }
    }

    const STEP: Point = Point { x: 102., y: 50. };

    fn tiles() -> [Tile; 3] {
        NAMES.map(|name| Tile::new(name, div().h(10.)).least(1, 1))
    }

    fn film(reduced: bool) -> (Film, Value<Vec<TilePlace>>, Log<Vec<TilePlace>>) {
        let (value, log) = (Value::new(places()), Log::default());
        let mut film = Film::with_motion(Theme::light().tiles(tiles(), &value, &options(), logging(&log)), reduced);
        film.rest();
        (film, value, log)
    }

    fn tile(ui: &Ui, i: usize) -> NodeId {
        ui.access_tree().into_iter().find(|n| n.label == NAMES[i]).expect("the tile").id
    }

    fn at(film: &Film, i: usize) -> Rect {
        let field = film.ui.drawn_bounds(widget(&film.ui)).unwrap();
        let b = film.ui.drawn_bounds(tile(&film.ui, i)).unwrap();
        Rect::new(b.x - field.x, b.y - field.y, b.w, b.h)
    }

    fn said(film: &Film, i: usize) -> String {
        match film.ui.access(tile(&film.ui, i)).unwrap().value.clone() {
            AccessValue::Text(words) => words,
            _ => String::new(),
        }
    }

    /// The head of a tile, and its lower right corner.
    fn head(film: &Film, i: usize) -> Point {
        let b = film.ui.drawn_bounds(tile(&film.ui, i)).unwrap();
        point(b.x + 20., b.y + 20.)
    }

    fn corner(film: &Film, i: usize) -> Point {
        let b = film.ui.drawn_bounds(tile(&film.ui, i)).unwrap();
        point(b.x + b.w - 6., b.y + b.h - 6.)
    }

    fn drag(film: &mut Film, from: Point, columns: f32, rows: f32) {
        let to = point(from.x + columns * STEP.x, from.y + rows * STEP.y);
        press(&mut film.ui, from);
        move_to(&mut film.ui, point((from.x + to.x) / 2., (from.y + to.y) / 2.));
        film.go(0.05);
        move_to(&mut film.ui, to);
        film.go(0.05);
        release(&mut film.ui, to);
        film.rest();
    }

    #[test]
    fn places_that_are_not_tidy_fall_up_and_apart() {
        let least = [(1, 1); 3];
        assert_eq!(tidy(places(), &least, 4), places());
        let over = vec![place(0, 7, 9, 0), place(3, 7, 2, 1)];
        assert_eq!(tidy(over, &least, 4), [place(0, 0, 4, 1), place(2, 1, 2, 1), place(0, 2, 4, 3)]);
        assert_eq!(tidy(places(), &[(3, 5)], 4), [place(0, 0, 3, 5)]);
        assert_eq!(tidy(vec![place(5, usize::MAX, usize::MAX, usize::MAX)], &[(1, 1)], 1), [place(0, 0, 1, TALLEST)]);
    }

    #[test]
    fn a_tile_goes_where_it_is_wanted_and_the_others_make_room() {
        let to = |held, want| arranged(&places(), held, want, Part::Whole, 4);
        // Past the middle of the one that stands there.
        assert_eq!(to(0, place(2, 1, 2, 2)), [place(2, 0, 2, 2), place(2, 2, 2, 4), place(0, 6, 4, 2)]);
        assert_eq!(to(0, place(2, 2, 2, 2)), [place(2, 4, 2, 2), place(2, 0, 2, 4), place(0, 6, 4, 2)]);
        assert_eq!(to(2, place(0, 0, 4, 2)), [place(0, 2, 2, 2), place(2, 2, 2, 4), place(0, 0, 4, 2)]);
        assert_eq!(to(1, place(2, 9, 2, 4)), [place(0, 0, 2, 2), place(2, 4, 2, 4), place(0, 2, 4, 2)]);
        for held in 0..3 {
            assert_eq!(to(held, places()[held]), places(), "it stays where it is");
        }
        let grown = arranged(&places(), 0, place(0, 0, 3, 3), Part::Corner, 4);
        assert_eq!(grown, [place(0, 0, 3, 3), place(2, 3, 2, 4), place(0, 7, 4, 2)]);
    }

    #[test]
    fn no_two_tiles_are_in_one_place_and_none_could_be_higher() {
        let mut places = tidy(vec![place(0, 0, 3, 2), place(3, 0, 2, 5), place(1, 2, 2, 1)], &[(1, 1); 7], 6);
        for step in 0..400 {
            let of = |n: usize, k: usize| (crate::effects::chance(step * 7 + k) * n as f32) as usize;
            let held = of(7, 0);
            let part = if of(2, 1) == 0 { Part::Whole } else { Part::Corner };
            let was = places[held];
            let want = match part {
                Part::Whole => TilePlace { column: of(6, 2), row: of(12, 3), ..was },
                Part::Corner => TilePlace { columns: 1 + of(6 - was.column, 2), rows: 1 + of(5, 3), ..was },
            };
            places = arranged(&places, held, within(want, (1, 1), 6), part, 6);
            assert_eq!(tidy(places.clone(), &[(1, 1); 7], 6), places, "step {step}");
            for (i, a) in places.iter().enumerate() {
                assert!(a.column + a.columns <= 6);
                for b in &places[..i] {
                    let meet = a.shares_a_column_with(b) && a.row < b.below() && b.row < a.below();
                    assert!(!meet, "step {step}: {a:?} and {b:?}");
                }
            }
        }
    }

    #[test]
    fn tiles_lie_on_the_grid_and_say_where() {
        let (film, ..) = film(false);
        assert_eq!(at(&film, 0), Rect::new(0., 0., 196., 92.));
        assert_eq!(at(&film, 1), Rect::new(204., 0., 196., 192.));
        assert_eq!(at(&film, 2), Rect::new(0., 200., 400., 92.));
        assert_eq!(said(&film, 2), "Column 1, row 5, 4 by 2");
        assert_eq!(film.ui.layout_size(widget(&film.ui)).unwrap().h, 292.);
        assert_eq!((film.ui.wants_frame(), film.ui.next_wake()), (false, None));
    }

    #[test]
    fn a_tile_is_pulled_by_its_head_and_the_hole_shows_where_it_goes() {
        for reduced in [false, true] {
            let (mut film, value, log) = film(reduced);
            let from = head(&film, 0);
            press(&mut film.ui, from);
            move_to(&mut film.ui, point(from.x + 2., from.y));
            assert_eq!(at(&film, 0).x, 0., "a press is no drag yet");
            move_to(&mut film.ui, point(from.x + 180., from.y + 30.));
            assert_eq!((at(&film, 0).x, at(&film, 0).y), (180., 30.), "it goes with the hand");
            film.rest();
            assert_eq!(said(&film, 0), "Lifted, Column 3, row 1, 2 by 2");
            let hole = film.ui.drawn_bounds(child(&film.ui, widget(&film.ui), 0)).unwrap();
            assert_eq!((hole.x, hole.y, hole.w, hole.h), (204., 0., 196., 92.));
            assert!(log.borrow().is_empty());
            release(&mut film.ui, point(from.x + 180., from.y + 30.));
            film.rest();
            assert_eq!(at(&film, 0), Rect::new(204., 0., 196., 92.));
            assert_eq!(at(&film, 1), Rect::new(204., 100., 196., 192.));
            let wanted = vec![place(2, 0, 2, 2), place(2, 2, 2, 4), place(0, 6, 4, 2)];
            assert_eq!((value.get(), log.borrow().as_slice()), (wanted.clone(), [wanted].as_slice()));
        }
    }

    #[test]
    fn a_finger_scrolls_from_a_tile_and_takes_it_after_a_moment() {
        let (view, log, clicks) = (Slot::default(), Log::default(), Log::<()>::default());
        let menu = {
            let clicks = clicks.clone();
            div().size(30.).access_label("Menu").on_click(move |_, _| clicks.borrow_mut().push(()))
        };
        let list = NAMES.map(|name| Tile::new(name, div().h(10.)).least(1, 1));
        let [first, second, third] = list;
        let was = [place(0, 0, 4, 4), place(0, 4, 4, 4), place(0, 8, 4, 4)];
        let grid = Theme::light().tiles([first, second.beside(menu), third], was.to_vec(), &options(), logging(&log));
        let page = div().w(400.).h(300.).slot(&view).overflow_y_scroll().flex_col();
        let mut film = Film::of(page.child(grid.flex_shrink_0()).child(div().h(400.).flex_shrink_0()));
        film.rest();
        let scrolled = |film: &Film| film.ui.scroll_y(view.get().unwrap()).unwrap();
        film.ui.set_pointer_is_finger(true);
        fn beside(film: &Film) -> Point {
            let menu = film.ui.access_tree().into_iter().find(|n| n.label == "Menu").expect("the menu").id;
            film.ui.drawn_bounds(menu).unwrap().center()
        }
        for from in [|film: &Film| head(film, 1), |film: &Film| corner(film, 0), beside] {
            film.ui.scroll_to(view.get().unwrap(), 0.);
            film.rest();
            let at = from(&film);
            drag(&mut film, at, 0., -2.);
            assert!((scrolled(&film) - 100.).abs() < 1., "from {at:?}: {}", scrolled(&film));
        }
        assert!(log.borrow().is_empty() && clicks.borrow().is_empty(), "{log:?} {clicks:?}");
        let at = beside(&film);
        film.go(1.);
        click(&mut film.ui, at);
        assert_eq!(clicks.borrow().len(), 1);
        // A finger slips a bit in a tap.
        press(&mut film.ui, at);
        move_to(&mut film.ui, point(at.x, at.y + 6.));
        release(&mut film.ui, point(at.x, at.y + 6.));
        assert_eq!(clicks.borrow().len(), 2);
        // One that rests on the head holds the tile, and does nothing if it goes away again.
        film.ui.scroll_to(view.get().unwrap(), 0.);
        film.rest();
        let at = head(&film, 0);
        press(&mut film.ui, at);
        film.go(0.5);
        assert!(said(&film, 0).starts_with("Lifted"), "{}", said(&film, 0));
        release(&mut film.ui, at);
        film.rest();
        assert!(log.borrow().is_empty());
        press(&mut film.ui, at);
        film.go(0.5);
        move_to(&mut film.ui, point(at.x, at.y + 60.));
        film.go(0.05);
        move_to(&mut film.ui, point(at.x, at.y + 150.));
        film.go(0.05);
        release(&mut film.ui, point(at.x, at.y + 150.));
        film.rest();
        assert_eq!(*log.borrow(), [[place(0, 4, 4, 4), place(0, 0, 4, 4), place(0, 8, 4, 4)]]);
        assert_eq!(film.ui.next_wake(), None);
    }

    #[test]
    fn the_corner_makes_a_tile_larger_and_no_smaller_than_it_may_be() {
        let (mut film, value, _) = film(false);
        let from = corner(&film, 0);
        drag(&mut film, from, 1.1, 0.9);
        assert_eq!(value.get(), [place(0, 0, 3, 3), place(2, 3, 2, 4), place(0, 7, 4, 2)]);
        assert_eq!(at(&film, 0), Rect::new(0., 0., 298., 142.));
        let from = corner(&film, 0);
        drag(&mut film, from, 9., 0.);
        assert_eq!(value.get()[0], place(0, 0, 4, 3), "it ends with the grid");
        let from = corner(&film, 0);
        press(&mut film.ui, from);
        move_to(&mut film.ui, point(-50., -50.));
        assert_eq!((at(&film, 0).w, at(&film, 0).h), (94., 42.));
        release(&mut film.ui, point(-50., -50.));
        film.rest();
        assert_eq!(value.get()[0], place(0, 0, 1, 1));
    }

    #[test]
    fn a_tile_put_back_where_it_was_tells_nobody() {
        let (mut film, _, log) = film(false);
        let from = head(&film, 0);
        drag(&mut film, from, 0.3, 0.2);
        assert_eq!((at(&film, 0).x, log.borrow().len()), (0., 0));
    }

    #[test]
    fn the_keys_go_from_tile_to_tile_move_one_and_change_its_size() {
        let (mut film, value, log) = film(false);
        film.ui.focus_next();
        let focused = |film: &Film| (0..3).find(|&i| film.ui.focused() == Some(tile(&film.ui, i)));
        for (name, wanted) in [("right", 1), ("down", 2), ("up", 1), ("end", 2), ("home", 0), ("left", 0)] {
            assert!(key(&mut film.ui, name));
            assert_eq!(focused(&film), Some(wanted), "{name}");
        }
        for name in ["space", "right", "right"] {
            key(&mut film.ui, name);
        }
        assert_eq!(said(&film, 0), "Lifted, Column 3, row 1, 2 by 2");
        key(&mut film.ui, "down");
        assert_eq!(said(&film, 0), "Lifted, Column 3, row 5, 2 by 2", "past the one under it");
        film.ui.key(&Key { name: "left".into(), shift: true, ..Default::default() });
        film.ui.key(&Key { name: "down".into(), shift: true, ..Default::default() });
        assert_eq!(said(&film, 0), "Lifted, Column 3, row 5, 1 by 3");
        assert!(log.borrow().is_empty());
        key(&mut film.ui, "space");
        let wanted = vec![place(2, 4, 1, 3), place(2, 0, 2, 4), place(0, 7, 4, 2)];
        assert_eq!((value.get(), log.borrow().len()), (wanted.clone(), 1));
        for name in ["space", "up", "escape"] {
            key(&mut film.ui, name);
        }
        film.rest();
        assert_eq!((value.get(), log.borrow().len(), focused(&film)), (wanted, 1, Some(0)));
        assert_eq!(at(&film, 0).y, 200.);
    }

    #[test]
    fn what_is_beside_the_name_does_not_move_the_tile() {
        let (log, moved) = (Log::default(), Log::default());
        let mut pressed = logging(&log);
        let button = div().size(20.).on_click(move |ui, _| pressed(ui, ()));
        let tile = Tile::new("Orders", div()).beside(button);
        let places = vec![place(0, 0, 2, 2)];
        let mut film = Film::of(Theme::light().tiles([tile], places, &options(), logging(&moved)));
        film.rest();
        let b = at(&film, 0);
        let on = point(b.x + b.w - INSET - 10., b.y + 18.);
        press(&mut film.ui, on);
        move_to(&mut film.ui, point(on.x + 3., on.y + 90.));
        assert_eq!(at(&film, 0), b);
        release(&mut film.ui, on);
        assert_eq!((log.borrow().len(), moved.borrow().len()), (1, 0));
    }

    #[test]
    fn a_page_drawn_again_with_other_tiles_or_columns_arranges_them() {
        let view = View::new((3, 4), |&(count, columns): &(usize, usize), _: &View<(usize, usize)>| {
            let tiles = tiles().into_iter().take(count);
            let options = TileOptions { columns, ..options() };
            Theme::light().tiles(tiles, places(), &options, |_, _| {})
        });
        let mut film = Film::of(view.el());
        film.rest();
        let from = head(&film, 1);
        press(&mut film.ui, from);
        move_to(&mut film.ui, point(from.x - 100., from.y));
        view.update(&mut film.ui, |state| state.0 = 2);
        film.go(0.1);
        release(&mut film.ui, from);
        film.rest();
        assert_eq!((at(&film, 0), at(&film, 1)), (Rect::new(0., 0., 196., 92.), Rect::new(204., 0., 196., 192.)));
        view.update(&mut film.ui, |state| *state = (3, 2));
        film.rest();
        assert_eq!(at(&film, 0), Rect::new(0., 0., 400., 92.));
        assert_eq!((at(&film, 1), at(&film, 2).y), (Rect::new(0., 100., 400., 192.), 300.));
    }

    #[test]
    fn an_arrow_goes_to_the_next_box_straight_ahead() {
        let wide = [Rect::new(0., 0., 50., 50.), Rect::new(0., 60., 500., 50.), Rect::new(0., 200., 50., 50.)];
        assert_eq!((toward(&wide, 0, "down"), toward(&wide, 2, "up")), (Some(1), Some(1)));
        let boxes = [(0., 0.), (100., 40.), (300., 0.), (0., 100.)].map(|(x, y)| Rect::new(x, y, 50., 50.));
        assert_eq!(["left", "right", "up", "down"].map(|key| toward(&boxes, 0, key)), [None, Some(1), None, Some(3)]);
        assert_eq!(
            (toward(&boxes, 2, "left"), toward(&boxes, 9, "left"), toward(&boxes, 0, "a")),
            (Some(1), None, None)
        );
    }
}
