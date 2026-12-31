//! A kanban board: cards in columns, which the user carries from one to another.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use organza::style::{Dimension, Display};
use organza::{
    AccessValue, Canvas, Color, Corners, Cursor, DragEvent, DragPhase, El, FONT_SEMIBOLD, Key, KeyModifiers, Lasting,
    Local, NodeId, Point, Role, ScrollMetrics, Slot, Ui, canvas, div, point, text,
};

use super::{
    Grasp, REST, Spot, dashed_box, lay, on_size, restyle, rewrite, scroll_by_finger, scroll_near_edge, shadows, step,
};
use crate::callback::Callback;
use crate::effects::follow::{Moves, Spring, run};
use crate::outline::move_focus;
use crate::theme::DISABLED;
use crate::value::{Given, Show};
use crate::{Theme, Value};

/// The least width of a column, and the space between two.
const LEAST: f32 = 150.;
const GAP: f32 = 12.;
/// The space between a column and what is in it, and between two cards.
const INSET: f32 = 10.;
const APART: f32 = 8.;
/// The height of a title.
const HEAD: f32 = 46.;
/// The corners of a column and of a card.
const ROUND: f32 = 18.;
const CARD_ROUND: f32 = 12.;
/// The most that a carried card leans, in degrees, and the speed at which it does, in logical pixels a second.
const LEAN: f32 = 7.;
const LEANS_AT: f32 = 1400.;
/// What lies over what: the titles over the cards, and a carried card over the titles.
const OVER_CARDS: i16 = 1;
const OVER_ALL: i16 = 2;

/// Where each card is: for each column the ids of its cards, from the top down.
type Places = Vec<Vec<u64>>;

/// A column of a [`Theme::board`].
pub struct BoardColumn {
    title: String,
    mark: Option<Color>,
    most: Option<usize>,
    foot: Option<El>,
}

impl BoardColumn {
    /// A column with `title` over its cards, and their number beside that.
    pub fn new(title: impl Into<String>) -> BoardColumn {
        BoardColumn { title: title.into(), mark: None, most: None, foot: None }
    }

    /// Puts a dot of a colour before the title.
    pub fn mark(mut self, color: Color) -> BoardColumn {
        self.mark = Some(color);
        self
    }

    /// Says how many cards the column should have at most, such as the work that is done at once. The number beside the title says it
    /// too, and warns when there are more. The user can still put more there.
    pub fn most(mut self, cards: usize) -> BoardColumn {
        self.most = Some(cards);
        self
    }

    /// Puts an element under the last card, such as a button that adds one.
    pub fn foot(mut self, foot: impl Into<El>) -> BoardColumn {
        self.foot = Some(foot.into());
        self
    }
}

/// A card of a [`Theme::board`].
pub struct BoardCard {
    id: u64,
    name: String,
    content: El,
    on_open: Option<Callback<()>>,
}

impl BoardCard {
    /// A card with `content` on it. `id` names it in the places of the board: no two cards have the same one. `name` is what a
    /// screen reader says.
    pub fn new(id: u64, name: impl Into<String>, content: impl Into<El>) -> BoardCard {
        BoardCard { id, name: name.into(), content: content.into(), on_open: None }
    }

    /// Calls `f` when the user opens the card, by a click or with Enter.
    pub fn on_open(mut self, mut f: impl FnMut(&mut Ui) + 'static) -> BoardCard {
        self.on_open = Some(Callback::new(move |ui, ()| f(ui)));
        self
    }
}

/// A card that the user has put in another place of a [`Theme::board`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BoardMove {
    /// The id of the card.
    pub card: u64,
    /// The column that it is in now, counted from 0.
    pub column: usize,
    /// Its place there, counted from 0 at the top.
    pub index: usize,
    /// Where all the cards are now: for each column the ids of its cards.
    pub places: Vec<Vec<u64>>,
}

/// What the board knows of a column.
struct Column {
    title: String,
    most: Option<usize>,
    plate: Slot,
    head: Slot,
    number: Slot,
    foot: Slot,
}

struct Card {
    id: u64,
    name: String,
    node: Slot,
    on_open: Option<Callback<()>>,
}

/// Where a card is on its way.
#[derive(Clone, Copy, Default)]
struct Way {
    at: Spot,
    /// How far it is lifted, and how much it leans.
    lift: Spring,
    lean: Spring,
    /// How far a new card has come.
    come: Spring,
    high: f32,
    /// How far from the left it was at the last step.
    was: f32,
}

/// The card that the pointer has.
struct Held {
    id: u64,
    down: Point,
    last: Point,
    /// Where on the card the pointer took it.
    grip: Point,
    grasp: Grasp,
    /// The column and the place there where it would come.
    to: (usize, usize),
}

struct State {
    me: Weak<State>,
    theme: Given<Theme>,
    columns: Given<Vec<Column>>,
    cards: Given<Vec<Card>>,
    places: Value<Places>,
    view: Slot,
    body: Slot,
    /// Where the carried card would come.
    hint: Slot,
    /// What a screen reader is told of a move.
    said: Slot,
    ways: RefCell<HashMap<u64, Way>>,
    /// Where the element under each column is.
    feet: RefCell<Vec<Spring>>,
    /// The width of a column. 0 before the first layout.
    wide: Cell<f32>,
    held: RefCell<Option<Held>>,
    /// The card that Tab stops at.
    stop: Cell<Option<u64>>,
    moves: Moves,
    on_move: Callback<BoardMove>,
}

/// `places` with `card` in `column` at `index`.
fn moved(places: &Places, card: u64, (column, index): (usize, usize)) -> Places {
    let mut next = places.clone();
    next.iter_mut().for_each(|cards| cards.retain(|&id| id != card));
    if let Some(cards) = next.get_mut(column) {
        cards.insert(index.min(cards.len()), card);
    }
    next
}

/// The column of `card` and its place there.
fn place_of(places: &Places, card: u64) -> Option<(usize, usize)> {
    let at = |(column, cards): (usize, &Vec<u64>)| Some((column, cards.iter().position(|&id| id == card)?));
    places.iter().enumerate().find_map(at)
}

impl State {
    /// Where the cards are, of those that there are.
    fn places(&self) -> Places {
        let (cards, count) = (self.cards.get(), self.columns.get().len());
        let mut left: Vec<u64> = cards.iter().map(|card| card.id).collect();
        let mut places = self.places.get();
        places.resize(count, Vec::new());
        for column in &mut places {
            column.retain(|id| left.iter().position(|other| other == id).map(|at| left.swap_remove(at)).is_some());
        }
        places
    }

    /// Where they show: a carried card is where it would come.
    fn shown(&self) -> Places {
        let places = self.places();
        match &*self.held.borrow() {
            Some(held) if held.grasp == Grasp::Carried => moved(&places, held.id, held.to),
            _ => places,
        }
    }

    fn carried(&self) -> Option<u64> {
        self.held.borrow().as_ref().filter(|held| held.grasp == Grasp::Carried).map(|held| held.id)
    }

    fn node_of(&self, id: u64) -> Option<NodeId> {
        self.cards.get().iter().find(|card| card.id == id)?.node.get()
    }

    fn left_of(&self, column: usize) -> f32 {
        column as f32 * (self.wide.get() + GAP)
    }

    /// Gives all its size and its place, to which the cards glide, or are put `at_once`.
    fn arrange(self: &Rc<Self>, ui: &mut Ui, at_once: bool) {
        let (columns, cards) = (self.columns.get(), self.cards.get());
        let view = self.view.get().and_then(|view| ui.scroll_metrics(view)).map(|metrics| metrics.view);
        let (Some(view), Some(body)) = (view.filter(|view| view.w > 0.), self.body.get()) else { return };
        let count = columns.len().max(1) as f32;
        let wide = ((view.w - GAP * (count - 1.)) / count).max(LEAST).floor();
        let at_once = self.wide.replace(wide) != wide || at_once;
        let inner = wide - 2. * INSET;
        for node in cards.iter().filter_map(|card| card.node.get()).chain(columns.iter().filter_map(|c| c.foot.get())) {
            restyle(ui, node, |s| s.size.width = Dimension::Length(inner));
        }
        ui.layout();
        let high = |ui: &Ui, slot: &Slot| slot.get().and_then(|node| ui.layout_size(node)).map_or(0., |size| size.h);

        let (shown, carried) = (self.shown(), self.carried());
        let mut ways = self.ways.borrow_mut();
        ways.retain(|id, _| cards.iter().any(|card| card.id == *id));
        let mut feet = self.feet.borrow_mut();
        let had_feet = feet.len();
        feet.resize(columns.len(), Spring::default());
        let mut lowest: f32 = 0.;
        for (index, column) in columns.iter().enumerate() {
            let x = self.left_of(index);
            let mut y = HEAD;
            for (place, &id) in shown[index].iter().enumerate() {
                let Some(card) = cards.iter().find(|card| card.id == id) else { continue };
                let Some(node) = card.node.get() else { continue };
                let (to, high) = (point(x + INSET, y), high(ui, &card.node));
                let is_new = !ways.contains_key(&id);
                let way = ways.entry(id).or_default();
                (way.high, way.come.aim) = (high, 1.);
                way.at.aim(to);
                if is_new {
                    way.at.put(to);
                }
                if at_once {
                    way.come.jump();
                }
                if at_once && carried != Some(id) {
                    way.at.put(to);
                }
                lay(ui, node, to, None, None);
                restyle(ui, node, |s| s.display = Display::Flex);
                if carried == Some(id)
                    && let Some(hint) = self.hint.get()
                {
                    lay(ui, hint, to, Some(inner), Some(high));
                }
                let words = format!("{}, {}/{}", column.title, place + 1, shown[index].len());
                ui.set_access(node, |a| a.value = AccessValue::Text(words));
                y += high + APART;
            }
            if let Some(foot) = column.foot.get() {
                feet[index].aim = y;
                if at_once || index >= had_feet {
                    feet[index].jump();
                }
                lay(ui, foot, point(x + INSET, y), None, None);
                y += high(ui, &column.foot) + APART;
            }
            lowest = lowest.max(y - APART + INSET);
        }
        // Those in no column are not there.
        for card in cards.iter().filter(|card| place_of(&shown, card.id).is_none()) {
            ways.remove(&card.id);
            if let Some(node) = card.node.get() {
                restyle(ui, node, |s| s.display = Display::None);
            }
        }
        drop((ways, feet));
        let lowest = lowest.max(view.h);
        let all = count * (wide + GAP) - GAP;
        restyle(ui, body, |s| {
            s.size.width = Dimension::Length(all);
            s.size.height = Dimension::Length(lowest);
        });
        for (index, column) in columns.iter().enumerate() {
            let x = self.left_of(index);
            if let Some(plate) = column.plate.get() {
                lay(ui, plate, point(x, 0.), Some(wide), Some(lowest));
            }
            if let Some(head) = column.head.get() {
                lay(ui, head, point(x, 0.), Some(wide), None);
            }
            self.count(ui, column, shown[index].len());
        }
        if let Some(hint) = self.hint.get() {
            ui.set_opacity(hint, if carried.is_some() { 1. } else { 0. });
        }
        self.stop_at(ui, self.stop.get());
        self.put(ui);
    }

    /// Shows how many cards a column has.
    fn count(&self, ui: &mut Ui, column: &Column, cards: usize) {
        let theme = self.theme.get();
        let words = column.most.map_or(cards.to_string(), |most| format!("{cards}/{most}"));
        rewrite(ui, column.number.get(), &words);
        if let Some(number) = column.number.get() {
            let is_over = column.most.is_some_and(|most| cards > most);
            ui.set_text_color(number, if is_over { theme.warning } else { theme.muted });
        }
    }

    /// Draws the cards where they are on their way.
    fn put(&self, ui: &mut Ui) {
        let (theme, ways) = (self.theme.get(), self.ways.borrow());
        for card in self.cards.get().iter() {
            let (Some(node), Some(way)) = (card.node.get(), ways.get(&card.id)) else { continue };
            let (off, lift, come) = (way.at.off(), way.lift.now, way.come.now.clamp(0., 1.));
            ui.set_paint(node, |p| {
                p.transform.translate = off;
                p.transform.scale = (1. + 0.035 * lift) * (0.92 + 0.08 * come);
                p.transform.rotate = way.lean.now;
                p.opacity = come;
                p.shadows = shadows(&theme, lift).into();
            });
        }
        let feet = self.feet.borrow();
        for (column, foot) in self.columns.get().iter().zip(feet.iter()) {
            if let Some(node) = column.foot.get() {
                ui.set_paint(node, |p| p.transform.translate = point(0., foot.now - foot.aim));
            }
        }
    }

    /// Moves all on by a step.
    fn step(self: &Rc<Self>, ui: &mut Ui, secs: Option<f32>) -> bool {
        let carried = self.carried();
        let mut goes_on = false;
        if let Some(id) = carried {
            if let (Some(view), Some(at)) = (self.view.get(), self.held.borrow().as_ref().map(|held| held.last)) {
                goes_on |= scroll_near_edge(ui, view, at, secs.unwrap_or(1. / 60.));
            }
            self.follow(ui);
            if let Some(way) = self.ways.borrow_mut().get_mut(&id) {
                let speed = secs.map_or(0., |secs| (way.at.x.now - way.was) / secs.max(1e-3));
                way.lean.aim = (speed / LEANS_AT).clamp(-1., 1.) * LEAN;
                goes_on |= speed != 0.;
            }
        }
        for (id, way) in self.ways.borrow_mut().iter_mut() {
            let holds = carried == Some(*id);
            way.lift.aim = if holds { 1. } else { 0. };
            if !holds {
                way.lean.aim = 0.;
                goes_on |= way.at.step(secs, 21., 0.82);
            }
            way.was = way.at.x.now;
            goes_on |= step(&mut way.lift, secs, 24., 0.9, 0.004);
            goes_on |= step(&mut way.lean, secs, 16., 0.55, 0.05);
            goes_on |= step(&mut way.come, secs, 18., 1., 0.004);
        }
        for foot in self.feet.borrow_mut().iter_mut() {
            goes_on |= step(foot, secs, 21., 1., 0.1);
        }
        self.put(ui);
        if !goes_on && carried.is_none() {
            // What was carried has landed.
            for node in self.cards.get().iter().filter_map(|card| card.node.get()) {
                ui.set_z_index(node, 0);
            }
        }
        goes_on
    }

    fn play(self: &Rc<Self>, ui: &mut Ui) {
        let Some(body) = self.body.get() else { return };
        let state = self.clone();
        run(ui, body, &self.moves, move |ui, _, secs| state.step(ui, secs));
    }

    /// The window point `p` on the body.
    fn on_body(&self, ui: &Ui, p: Point) -> Option<Point> {
        let body = ui.bounds(self.body.get()?)?;
        Some(point(p.x - body.x, p.y - body.y))
    }

    /// Has the carried card be where the pointer is, and finds the place that it would come to.
    fn follow(self: &Rc<Self>, ui: &mut Ui) {
        let Some((id, at, before)) = self.held.borrow().as_ref().map(|held| {
            let at = held.last;
            (held.id, point(at.x - held.grip.x, at.y - held.grip.y), held.to)
        }) else {
            return;
        };
        let Some(at) = self.on_body(ui, at) else { return };
        let high = {
            let mut ways = self.ways.borrow_mut();
            let Some(way) = ways.get_mut(&id) else { return };
            way.at.put(at);
            way.high
        };
        let to = self.nearest(id, at, high);
        if to != before {
            if let Some(held) = &mut *self.held.borrow_mut() {
                held.to = to;
            }
            self.arrange(ui, false);
        }
        self.put(ui);
    }

    /// The place that the card `id` comes to when it is let go at `at`.
    fn nearest(&self, id: u64, at: Point, high: f32) -> (usize, usize) {
        let places = self.places();
        let wide = self.wide.get();
        let across = at.x + wide / 2. - INSET;
        let column = (across / (wide + GAP)).floor().clamp(0., places.len().saturating_sub(1) as f32) as usize;
        let ways = self.ways.borrow();
        // The tops of the places between the others.
        let mut y = HEAD;
        let mut best = (f32::MAX, 0);
        let others = places.get(column).into_iter().flatten().filter(|&&other| other != id);
        let highs = others.map(|other| ways.get(other).map_or(0., |way| way.high));
        for (index, other) in highs.map(Some).chain([None]).enumerate() {
            // Near the end of a column a long card reaches further down than its place.
            let off = (at.y - y).abs();
            if off < best.0 {
                best = (off, index);
            }
            y += other.unwrap_or(high) + APART;
        }
        (column, best.1)
    }

    fn drag(self: &Rc<Self>, ui: &mut Ui, id: u64, e: DragEvent) {
        match e.phase {
            DragPhase::Start => {
                let at = self.ways.borrow().get(&id).map(|way| way.at.now());
                let (Some(on), Some(at)) = (self.on_body(ui, e.pos), at) else { return };
                let to = place_of(&self.places(), id).unwrap_or_default();
                let grip = point(on.x - at.x, on.y - at.y);
                let held = Held { id, down: e.pos, last: e.pos, grip, grasp: Grasp::Pressed, to };
                self.held.replace(Some(held));
                self.stop_at(ui, Some(id));
                if let Some(hint) = self.hint.get().filter(|_| ui.pointer_is_finger()) {
                    let state = self.clone();
                    ui.after(hint, REST, move |ui, _| {
                        let rests = |held: &Held| held.id == id && held.grasp == Grasp::Pressed;
                        if state.held.borrow().as_ref().is_some_and(rests) {
                            state.lift(ui);
                        }
                    });
                }
            }
            DragPhase::Move => {
                let Some((down, last, was)) = self.held.borrow().as_ref().map(|h| (h.down, h.last, h.grasp)) else {
                    return;
                };
                let now = was.after(ui, down, e.pos);
                if let Some(held) = &mut *self.held.borrow_mut() {
                    held.last = e.pos;
                    held.grasp = if now == Grasp::Scrolls { now } else { was };
                }
                match (was, now) {
                    (Grasp::Pressed, Grasp::Carried) => self.lift(ui),
                    (Grasp::Carried, _) => {
                        self.follow(ui);
                        self.play(ui);
                    }
                    (_, Grasp::Scrolls) => {
                        ui.cancel_click();
                        if let Some(view) = self.view.get() {
                            scroll_by_finger(ui, view, point(e.pos.x - last.x, e.pos.y - last.y));
                        }
                    }
                    _ => {}
                }
            }
            DragPhase::End => {
                if let Some(held) = self.held.take().filter(|held| held.grasp == Grasp::Carried) {
                    self.commit(ui, held.id, held.to);
                }
            }
        }
    }

    /// Takes the pressed card off the board.
    fn lift(self: &Rc<Self>, ui: &mut Ui) {
        ui.cancel_click();
        let Some(id) = self.held.borrow_mut().as_mut().map(|held| {
            held.grasp = Grasp::Carried;
            held.id
        }) else {
            return;
        };
        if let Some(node) = self.node_of(id) {
            ui.set_z_index(node, OVER_ALL);
        }
        self.follow(ui);
        self.arrange(ui, false);
        self.play(ui);
    }

    /// Leaves the carried card where it was. Returns whether there was one.
    fn let_go(self: &Rc<Self>, ui: &mut Ui) -> bool {
        let was = self.held.take().is_some_and(|held| held.grasp == Grasp::Carried);
        if was {
            self.arrange(ui, false);
            self.play(ui);
        }
        was
    }

    /// Puts the card `id` in its new place for the user. Returns whether that is another one.
    fn commit(self: &Rc<Self>, ui: &mut Ui, id: u64, to: (usize, usize)) -> bool {
        let before = self.places();
        let next = moved(&before, id, to);
        let is_other = next != before;
        if is_other {
            self.places.put(next.clone());
        }
        self.arrange(ui, false);
        self.play(ui);
        if is_other && let Some((column, index)) = place_of(&next, id) {
            self.say(ui, id, column, index + 1, next[column].len());
            self.places.tell(ui, &self.on_move, BoardMove { card: id, column, index, places: next });
        }
        is_other
    }

    /// Tells a screen reader where a card went.
    fn say(&self, ui: &mut Ui, id: u64, column: usize, at: usize, of: usize) {
        let (cards, columns) = (self.cards.get(), self.columns.get());
        let name = cards.iter().find(|card| card.id == id).map_or("", |card| &card.name);
        let words = format!("{name}: {}, {at}/{of}", columns[column].title);
        rewrite(ui, self.said.get(), &words);
    }

    /// Has Tab stop at the card `id`, or at the first one when that is not there.
    fn stop_at(&self, ui: &mut Ui, id: Option<u64>) {
        let places = self.places();
        let id = id.filter(|&id| place_of(&places, id).is_some()).or_else(|| places.iter().flatten().next().copied());
        self.stop.set(id);
        for card in self.cards.get().iter() {
            if let Some(node) = card.node.get() {
                ui.set_tab_index(node, if Some(card.id) == id { 0 } else { -1 });
            }
        }
    }

    /// Gives the focus to the card `id` and scrolls it into view, below the titles.
    fn go_to(&self, ui: &mut Ui, id: u64) {
        self.stop_at(ui, Some(id));
        let Some(node) = self.node_of(id) else { return };
        ui.layout();
        move_focus(ui, node);
        self.show_card(ui, id);
    }

    fn show_card(&self, ui: &mut Ui, id: u64) {
        let (Some(node), Some(view)) = (self.node_of(id), self.view.get()) else { return };
        ui.reveal(node);
        let top = self.ways.borrow().get(&id).map(|way| way.at.end().y - HEAD);
        if let (Some(top), Some(at)) = (top, ui.scroll_y(view))
            && top < at
        {
            ui.scroll_to(view, top);
        }
    }

    /// The place beside that of a card, for an arrow key: in a column to the side it is the one at the same height.
    /// `carries` says that the card itself goes there.
    fn beside(&self, id: u64, key: &str, carries: bool) -> Option<(usize, usize)> {
        let places = self.places();
        let (column, index) = place_of(&places, id)?;
        let count = places[column].len();
        let to = match key {
            "up" => (column, index.checked_sub(1)?),
            "down" => (column, Some(index + 1).filter(|&index| index < count)?),
            "home" => (column, 0),
            "end" => (column, count - 1),
            "left" | "right" => {
                let ways = self.ways.borrow();
                let way = ways.get(&id)?;
                let is_there = |&column: &usize| carries || !places[column].is_empty();
                let side = if key == "left" {
                    (0..column).rev().find(is_there)?
                } else {
                    (column + 1..places.len()).find(is_there)?
                };
                let middle = way.at.end().y + way.high / 2.;
                if carries {
                    let above = |id: &&u64| ways.get(id).is_some_and(|w| w.at.end().y + w.high / 2. < middle - 1.);
                    (side, places[side].iter().filter(above).count())
                } else {
                    let off = |id: &u64| ways.get(id).map_or(0., |w| (w.at.end().y + w.high / 2. - middle).abs());
                    let near = places[side].iter().map(off).enumerate().min_by(|a, b| a.1.total_cmp(&b.1))?;
                    (side, near.0)
                }
            }
            _ => return None,
        };
        Some(to)
    }

    fn key(self: &Rc<Self>, ui: &mut Ui, key: &Key) -> bool {
        if key.name == "escape" {
            return self.let_go(ui);
        }
        let focused = ui.focused();
        let id = self.cards.get().iter().find(|card| focused.is_some() && card.node.get() == focused).map(|c| c.id);
        let Some(id) = id.filter(|_| self.carried().is_none()) else { return false };
        if key.modifiers() == (KeyModifiers { option: true, ..Default::default() }) {
            let Some(to) = self.beside(id, &key.name, true) else { return false };
            self.commit(ui, id, to);
            self.go_to(ui, id);
            return true;
        }
        if key.modifiers() != Default::default() {
            return false;
        }
        let Some((column, index)) = self.beside(id, &key.name, false) else { return false };
        self.go_to(ui, self.places()[column][index]);
        true
    }

    fn open(&self, ui: &mut Ui, id: u64) {
        let cards = self.cards.get();
        if let Some(on_open) = cards.iter().find(|card| card.id == id).and_then(|card| card.on_open.as_ref()) {
            on_open.call(ui, ());
        }
    }

    /// Keeps the titles at the top of the view.
    fn stick(&self, ui: &mut Ui, view: NodeId) {
        let down = ui.scroll_y(view).unwrap_or(0.);
        for head in self.columns.get().iter().filter_map(|column| column.head.get()) {
            ui.set_paint(head, |p| p.transform.translate.y = down);
        }
    }
}

impl Show<Places> for State {
    fn show(&self, ui: &mut Ui, _: Places) {
        if let Some(state) = self.me.upgrade() {
            state.arrange(ui, false);
            state.play(ui);
        }
    }
}

impl Lasting for State {
    fn fits(&self, next: &Self) -> bool {
        self.places.fits(&next.places)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.on_move.go_on(&next.on_move);
        self.theme.take(&next.theme);
        self.columns.take(&next.columns);
        self.cards.take(&next.cards);
        self.places.go_on(ui, self, &next.places, false);
        let held = self.held.borrow().as_ref().map(|held| held.id);
        if held.is_some_and(|id| place_of(&self.places(), id).is_none()) {
            self.held.take();
        }
        self.arrange(ui, false);
        self.play(ui);
        if let Some(view) = self.view.get() {
            self.stick(ui, view);
        }
    }
}

impl Theme {
    /// A kanban board: `cards` in `columns`, which the user carries from one place to another. A card that the pointer
    /// takes is lifted off the board and leans as it moves, the others make room for it, and a dashed box shows where it will
    /// lie. Near an edge of the board it scrolls. Escape leaves the card where it was. A finger scrolls, and carries a card
    /// once it has rested on that. With the keyboard Tab stops at one card, the arrow keys go to the others, Option (Alt) with
    /// an arrow key moves the card, and a screen reader says where it went.
    ///
    /// `places` are the ids of the cards for each column, from the top down. A card that is in none of them does not show.
    /// `on_move` is called after each move, with the card, where it went, and the new places for the app to store. Give a
    /// [`Value`] to set the places from outside, as for an undo. All cards glide to the places that they get.
    ///
    /// The columns share the width of the element, down to 150 px each, and then the board scrolls sideways. The app sets
    /// the size of the element. Each card is as high as what is on it, and stays the same node wherever it goes.
    ///
    /// ```
    /// use organza::text;
    /// use organza_widgets::{BoardCard, BoardColumn, Theme};
    ///
    /// let theme = Theme::light();
    /// let columns = [BoardColumn::new("Ideas"), BoardColumn::new("In work").most(2), BoardColumn::new("Done")];
    /// let cards = [(1, "Draw a logo"), (2, "Write the text"), (3, "Buy the domain")];
    /// let cards = cards.map(|(id, name)| BoardCard::new(id, name, text(name)));
    /// let board = theme.board(columns, cards, vec![vec![1, 2], vec![], vec![3]], |_, moved| {
    ///     println!("{} is in column {} now", moved.card, moved.column);
    /// });
    /// # let _ = board.size_full();
    /// ```
    pub fn board(
        &self,
        columns: impl IntoIterator<Item = BoardColumn>,
        cards: impl IntoIterator<Item = BoardCard>,
        places: impl Into<Value<Vec<Vec<u64>>>>,
        on_move: impl FnMut(&mut Ui, BoardMove) + 'static,
    ) -> El {
        let plate = self.plate();
        let mut known = (Vec::new(), Vec::new());
        let (mut plates, mut heads, mut feet) = (Vec::new(), Vec::new(), Vec::new());
        for (index, BoardColumn { title, mark, most, foot }) in columns.into_iter().enumerate() {
            let column = Column {
                title,
                most,
                plate: Slot::default(),
                head: Slot::default(),
                number: Slot::default(),
                foot: Slot::default(),
            };
            plates.push(div().key(("plate", index)).slot(&column.plate).absolute().rounded(ROUND).bg(plate));
            let mark = mark.map(|color| div().flex_shrink_0().size(8.).rounded_full().bg(color));
            let words = text(&*column.title).role(Role::Heading).truncate().min_w_0().text_size(self.text_size);
            let number =
                text("").slot(&column.number).flex_shrink_0().tabular_numbers().text_size(self.text_size * 0.87);
            let head = div()
                .key(("head", index))
                .slot(&column.head)
                .z_index(OVER_CARDS)
                .absolute()
                // The ring of a card with the focus shows under it.
                .h(HEAD - 4.)
                .flex_row()
                .items_center()
                .gap(8.)
                .px(INSET + 6.)
                .rounded_corners(Corners { tl: ROUND, tr: ROUND, ..Default::default() })
                .bg(plate)
                .children(mark)
                .child(words.font_weight(FONT_SEMIBOLD).text_color(self.text))
                .child(number.text_color(self.muted));
            heads.push(head);
            feet.extend(
                foot.map(|foot| div().key(("foot", index)).slot(&column.foot).absolute().flex_col().child(foot)),
            );
            known.0.push(column);
        }
        let mut contents = Vec::new();
        let places: Value<Places> = places.into();
        let mut cards: Vec<BoardCard> = cards.into_iter().collect();
        // A screen reader finds them in the order in which they stand.
        let given = places.get();
        cards.sort_by_cached_key(|card| place_of(&given, card.id).unwrap_or((usize::MAX, 0)));
        for BoardCard { id, name, content, on_open } in cards {
            known.1.push(Card { id, name, node: Slot::default(), on_open });
            contents.push(content);
        }
        let state = Rc::new_cyclic(|me| State {
            me: me.clone(),
            theme: Given::new(self.clone()),
            columns: Given::new(known.0),
            cards: Given::new(known.1),
            places,
            view: Slot::default(),
            body: Slot::default(),
            hint: Slot::default(),
            said: Slot::default(),
            ways: RefCell::default(),
            feet: RefCell::default(),
            wide: Cell::new(0.),
            held: RefCell::default(),
            stop: Cell::new(None),
            moves: Moves::default(),
            on_move: Callback::new(on_move),
        });
        state.places.shown_by(&state);
        let shared = Local::of(&state);
        let cards = state.cards.get();
        let cards = cards.iter().zip(contents).map(|(card, content)| {
            let id = card.id;
            let (dragged, sized, opened) = (shared.clone(), shared.clone(), shared.clone());
            let el = div()
                .key(("card", id))
                .slot(&card.node)
                .role(Role::ListItem)
                .access_label(&*card.name)
                .focusable()
                .tab_index(-1)
                .absolute()
                .flex_col()
                .p(12.)
                .rounded(CARD_ROUND)
                .bg(self.surface)
                .shadows(shadows(self, 0.))
                .focus_ring(self.focus, 2., 1.)
                .cursor(Cursor::Grab)
                .text_size(self.text_size)
                .text_color(self.text)
                .child(content)
                .child(on_size(move |ui, size| {
                    let state = sized.get();
                    let before = state.ways.borrow().get(&id).map(|way| way.high);
                    if before.is_some_and(|high| high != size.h) {
                        state.arrange(ui, false);
                        state.play(ui);
                    }
                }))
                .on_drag(move |ui, _, e| dragged.get().drag(ui, id, e));
            el.when(card.on_open.is_some(), |el| el.on_click(move |ui, _| opened.get().open(ui, id)))
        });
        let cards: Vec<El> = cards.collect();
        let focus = self.focus;
        let hint = canvas(move |c: &mut Canvas| dashed_box(c, CARD_ROUND, focus));
        let hint = hint.key("hint").slot(&state.hint).absolute().access_hidden().ignore_pointer().opacity(0.);
        let body = div()
            .slot(&state.body)
            .role(Role::List)
            .relative()
            .flex_shrink_0()
            .children(plates)
            .child(hint)
            .children(feet)
            .children(cards)
            .children(heads);
        let (scrolled, measured, keys) = (shared.clone(), shared.clone(), shared.clone());
        let size = Cell::new(None);
        let view = div()
            .slot(&state.view)
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_scroll()
            .on_scroll(move |ui, view| scrolled.get().stick(ui, view))
            .on_scroll_metrics(move |ui, _, m: ScrollMetrics| {
                if size.replace(Some(m.view)) != Some(m.view) {
                    measured.get().arrange(ui, true);
                }
            })
            .child(body);
        // It takes no room and draws nothing.
        let said = text("").slot(&state.said).role(Role::Status).absolute().size(1.).overflow_hidden().opacity(0.);
        self.with_track(&state.view, view, true)
            .local(&shared)
            .min_w_0()
            .min_h_0()
            .disabled_opacity(DISABLED)
            .child(said)
            .on_key(move |ui, _, key| keys.get().key(ui, key))
    }
}
