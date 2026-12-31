//! Cards in columns that a hand moves from one to another, and a list that is put in order the same way.

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

use organza::style::{Dimension, LengthPercentageAuto};
use organza::{
    AccessValue, Canvas, Color, Cursor, DragEvent, DragPhase, El, FONT_SEMIBOLD, Key, Lasting, Local, NodeId, Point,
    Role, Shadow, Size, Slot, Timing, Transform, Ui, canvas, div, point, text,
};

use crate::callback::Callback;
use crate::effects::follow::{Moves, Spring, run};
use crate::glance::{on_size, on_width};
use crate::rows::{FOLLOW, is_near_edge, scroll_near_edges};
use crate::theme::DISABLED;
use crate::value::{Given, Show};
use crate::{Theme, Value};

/// The room between two columns, between two cards, and between a column and its cards.
const GAP: f32 = 12.;
const APART: f32 = 8.;
const INSET: f32 = 8.;
/// The height of the head of a column, and the least room for cards under it.
const HEAD: f32 = 40.;
const ROOM: f32 = 56.;
/// How far a press moves before it lifts the card.
const START: f32 = 4.;
/// How fast cards move to their places, in radians a second.
const QUICK: f32 = 18.;
/// How far a lifted card may lean, in degrees, and for how fast a hand.
const LEAN: f32 = 5.;
const FAST: f32 = 1600.;
/// The size of small text as a share of the text size.
const SMALL: f32 = 0.87;

/// A column of a [`Theme::board`]. A plain `&str` is one with that name.
#[derive(Clone, Debug, PartialEq)]
pub struct BoardColumn {
    name: String,
    tint: Option<Color>,
    most: Option<usize>,
}

impl BoardColumn {
    /// A column with this name.
    pub fn new(name: impl Into<String>) -> BoardColumn {
        BoardColumn { name: name.into(), tint: None, most: None }
    }

    /// Puts a dot of this colour before the name.
    pub fn tint(mut self, tint: Color) -> BoardColumn {
        self.tint = Some(tint);
        self
    }

    /// Says how many cards the column should have at most, such as the work that is done at once. It stands beside their
    /// number, as in "2/3", which warns by its colour when there are more. The user can still put one there.
    pub fn most(mut self, cards: usize) -> BoardColumn {
        self.most = Some(cards);
        self
    }

    /// The words and the colour of the number of its cards.
    fn count(&self, theme: &Theme, cards: usize) -> (String, Color) {
        let words = self.most.map_or(cards.to_string(), |most| format!("{cards}/{most}"));
        (words, if self.most.is_some_and(|most| cards > most) { theme.warning } else { theme.muted })
    }
}

impl From<&str> for BoardColumn {
    fn from(name: &str) -> BoardColumn {
        BoardColumn::new(name)
    }
}

/// A card of a [`Theme::board`], or a row of a [`Theme::sortable`].
pub struct BoardCard {
    name: String,
    child: El,
    on_open: Option<Callback<()>>,
}

impl BoardCard {
    /// A card with `child` on it. Screen readers call it `name`, and a board that is drawn again knows it by that: give
    /// each card one of its own.
    pub fn new(name: impl Into<String>, child: impl Into<El>) -> BoardCard {
        BoardCard { name: name.into(), child: child.into(), on_open: None }
    }

    /// Runs `open` at a press on the card that does not move it, and at Enter.
    pub fn on_open(mut self, mut open: impl FnMut(&mut Ui) + 'static) -> BoardCard {
        self.on_open = Some(Callback::new(move |ui, ()| open(ui)));
        self
    }
}

/// The look and the words of a [`Theme::board`], and the words of a [`Theme::sortable`]. They are English by default.
#[derive(Clone, Debug, PartialEq)]
pub struct BoardOptions {
    /// The least width of a column, 240 by default. Columns share a wider board. A list has none.
    pub width: f32,
    /// What stands between the place of a card and the count of them: "of", as in "2 of 3".
    pub of: String,
    /// What a screen reader says before the place of a card that is lifted: "Lifted".
    pub lifted: String,
    /// How to move a card, for screen readers: "Press Space to lift it, the arrow keys to move it" and so on.
    pub help: String,
}

impl Default for BoardOptions {
    fn default() -> BoardOptions {
        BoardOptions {
            width: 240.,
            of: "of".into(),
            lifted: "Lifted".into(),
            help: "Press Space to lift it, the arrow keys to move it, Space to put it down and Escape to put it back"
                .into(),
        }
    }
}

type Columns = Vec<Vec<usize>>;

/// What the value of a board says: which cards are in which column.
trait Order: Clone + PartialEq + 'static {
    const IS_LIST: bool;
    fn columns(self) -> Columns;
    fn of(columns: Columns) -> Self;
}

impl Order for Columns {
    const IS_LIST: bool = false;

    fn columns(self) -> Columns {
        self
    }

    fn of(columns: Columns) -> Self {
        columns
    }
}

impl Order for Vec<usize> {
    const IS_LIST: bool = true;

    fn columns(self) -> Columns {
        vec![self]
    }

    fn of(mut columns: Columns) -> Self {
        columns.swap_remove(0)
    }
}

/// Puts each of `cards` cards into one of `count` columns once. One that is in none comes at the end of the first.
fn tidy(columns: Columns, count: usize, cards: usize) -> Columns {
    let mut is_there = vec![false; cards];
    let mut tidied: Columns = vec![Vec::new(); count.max(1)];
    for (column, tidied) in columns.into_iter().zip(&mut tidied) {
        tidied.extend(column.into_iter().filter(|&i| i < cards && !std::mem::replace(&mut is_there[i], true)));
    }
    tidied[0].extend((0..cards).filter(|&i| !is_there[i]));
    tidied
}

/// The column of card `i`, and its row there.
fn place_of(columns: &Columns, i: usize) -> Option<(usize, usize)> {
    let at = |(c, column): (usize, &Vec<usize>)| Some((c, column.iter().position(|&other| other == i)?));
    columns.iter().enumerate().find_map(at)
}

/// Where a card is drawn, and how it looks there.
#[derive(Clone, Copy, Default)]
struct Look {
    x: Spring,
    y: Spring,
    /// How far it is lifted, and how much of it shows, from 0 to 1.
    lift: Spring,
    seen: Spring,
    /// How far it leans, in degrees.
    lean: Spring,
}

struct Card {
    /// What a redrawn board knows it by: its name, and which one of that name it is.
    key: String,
    node: Slot,
    size: Cell<Option<Size>>,
    /// Its place in the field. What it is away from that is drawn alone, without a layout.
    home: Cell<Option<Point>>,
    look: Cell<Look>,
    drawn: Cell<Option<(Transform, f32, f32)>>,
    on_open: Option<Callback<()>>,
}

/// The card that is lifted.
struct Lift {
    key: String,
    /// Where all cards were before.
    from: Columns,
    /// Where the hand holds it, from its corner, and where the hand is. None for the keyboard.
    hand: Option<(Point, Point)>,
}

struct Board<O> {
    theme: Given<Theme>,
    options: Given<BoardOptions>,
    columns: Given<Vec<BoardColumn>>,
    cards: RefCell<Vec<Rc<Card>>>,
    value: Value<O>,
    field: Slot,
    hole: Slot,
    panels: Vec<Slot>,
    counts: Vec<Slot>,
    width: Cell<f32>,
    /// The cards of each column as they are shown, with the lifted one where it would go.
    now: RefCell<Columns>,
    lift: RefCell<Option<Lift>>,
    /// The card and the place of a press that has not moved far yet, and whether the last press moved a card.
    pressed: RefCell<Option<(String, Point)>>,
    has_moved: Cell<bool>,
    /// The card that Tab goes to.
    current: RefCell<String>,
    /// Whether it looks after the edges of what it scrolls in.
    follows: Cell<bool>,
    moves: Moves,
    on_change: Callback<O>,
    me: Weak<Self>,
}

impl<O: Order> Board<O> {
    fn card(&self, key: &str) -> Option<(usize, Rc<Card>)> {
        let cards = self.cards.borrow();
        cards.iter().position(|card| card.key == key).map(|i| (i, cards[i].clone()))
    }

    /// The width of a column, and where column `c` begins.
    fn column(&self, c: usize) -> (f32, f32) {
        if O::IS_LIST {
            return (self.width.get(), 0.);
        }
        let count = self.panels.len() as f32;
        let wide = ((self.width.get() - GAP * (count - 1.)) / count).max(self.options.get().width);
        (wide, c as f32 * (wide + GAP))
    }

    /// The room around the cards of a column: at its sides, over them and under them.
    fn room() -> (f32, f32, f32) {
        if O::IS_LIST { (0., 0., 0.) } else { (INSET, HEAD, INSET) }
    }

    fn change(&self, card: &Card, f: impl FnOnce(&mut Look)) {
        let mut look = card.look.get();
        f(&mut look);
        card.look.set(look);
    }

    fn is_in_hand(&self, key: &str) -> bool {
        self.lift.borrow().as_ref().is_some_and(|lift| lift.hand.is_some() && lift.key == key)
    }

    /// Gives each card its place. They go there on their own, or at once.
    fn arrange(&self, ui: &mut Ui, at_once: bool) {
        let cards = self.cards.borrow().clone();
        let Some(field) = self.field.get().filter(|_| self.width.get() > 0.) else { return };
        if cards.iter().any(|card| card.size.get().is_none()) {
            return;
        }
        let (side, over, under) = Self::room();
        // Cards that come to a board which is there already show softly.
        let is_new = cards.iter().all(|card| card.home.get().is_none());
        let mut tallest = if O::IS_LIST { 0. } else { over + ROOM };
        for (c, column) in self.now.borrow().iter().enumerate() {
            let (x, mut y) = (self.column(c).1 + side, over);
            for &i in column {
                let card = &cards[i];
                let home = point(x, y);
                let had = card.home.replace(Some(home));
                self.change(card, |look| {
                    if !self.is_in_hand(&card.key) {
                        (look.x.aim, look.y.aim) = (x, y);
                    }
                    look.seen.aim = 1.;
                    if at_once || had.is_none() {
                        look.x.jump();
                        look.y.jump();
                    }
                    if at_once || is_new {
                        look.seen.jump();
                    }
                });
                if had != Some(home)
                    && let Some(node) = card.node.get()
                {
                    ui.set_style(node, |s| {
                        s.inset.left = LengthPercentageAuto::Length(x);
                        s.inset.top = LengthPercentageAuto::Length(y);
                    });
                }
                y += card.size.get().map_or(0., |size| size.h) + APART;
            }
            tallest = f32::max(tallest, y - APART + under);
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
        for card in &*self.cards.borrow() {
            let Some(home) = card.home.get() else { continue };
            let mut look = card.look.get();
            let was = card.drawn.get().map_or(look.x.now, |(drawn, ..)| home.x + drawn.translate.x);
            match secs {
                Some(secs) => {
                    // A card in a hand is where the hand is. It leans as it is pulled.
                    if self.is_in_hand(&card.key) && secs > 0. && !O::IS_LIST {
                        look.lean.aim = ((look.x.now - was) / secs / FAST).clamp(-1., 1.) * LEAN;
                    }
                    look.x.step(secs, QUICK, 0.86);
                    look.y.step(secs, QUICK, 0.86);
                    look.lift.step(secs, 22., 0.8);
                    look.seen.step(secs, 14., 1.);
                    look.lean.step(secs, 14., 0.6);
                }
                None => {
                    look.lean = Spring::at(0.);
                    [&mut look.x, &mut look.y, &mut look.lift, &mut look.seen].into_iter().for_each(Spring::jump);
                }
            }
            for (spring, near) in [
                (&mut look.x, 0.1),
                (&mut look.y, 0.1),
                (&mut look.lift, 0.004),
                (&mut look.seen, 0.004),
                (&mut look.lean, 0.02),
            ] {
                rests &= spring.rests(near) && spring.aim == spring.now;
            }
            // It leans no more once the hand is still, which the next frame tells.
            rests &= look.lean.aim == 0.;
            card.look.set(look);
            self.draw(ui, card, home, look);
        }
        !rests
    }

    fn draw(&self, ui: &mut Ui, card: &Card, home: Point, look: Look) {
        let (lift, seen) = (look.lift.now.max(0.), look.seen.now.clamp(0., 1.));
        let transform = Transform {
            scale: (1. + 0.025 * lift) * (0.94 + 0.06 * seen),
            translate: point(look.x.now - home.x, look.y.now - home.y),
            rotate: look.lean.now,
        };
        let drawn = Some((transform, lift, seen));
        let Some(node) = card.node.get().filter(|_| card.drawn.replace(drawn) != drawn) else { return };
        ui.set_paint(node, |p| {
            (p.transform, p.opacity) = (transform, seen);
            p.shadows = shadow(lift).into();
        });
        let index = i16::from(lift > 0.01 || look.x.now != look.x.aim || look.y.now != look.y.aim);
        // The lifted one is over those that make room for it.
        ui.set_z_index(node, index + i16::from(lift > 0.01));
    }

    /// Shows where the lifted card would go.
    fn show_hole(&self, ui: &mut Ui) {
        let Some(hole) = self.hole.get() else { return };
        let lifted = self.lift.borrow().as_ref().and_then(|lift| self.card(&lift.key));
        let place = lifted.and_then(|(i, card)| Some((i, card.home.get()?, card.size.get()?)));
        let theme = self.theme.get();
        let at = place.and_then(|(i, ..)| place_of(&self.now.borrow(), i));
        for (c, panel) in self.panels.iter().enumerate() {
            let is_goal = at.is_some_and(|(column, _)| column == c);
            if let Some(panel) = panel.get() {
                ui.set_paint(panel, |p| p.bg = panel_color(&theme, is_goal));
            }
        }
        ui.set_opacity(hole, if place.is_some() { 1. } else { 0. });
        // Without a card it is nowhere, or a view around would scroll as far as the last place was.
        let (home, size) = place.map_or_else(Default::default, |(_, home, size)| (home, size));
        ui.set_style(hole, |s| {
            s.inset.left = LengthPercentageAuto::Length(home.x);
            s.inset.top = LengthPercentageAuto::Length(home.y);
            s.size.width = Dimension::Length(size.w);
            s.size.height = Dimension::Length(size.h);
        });
    }

    /// Says where each card is: the counts of the columns, and the words for screen readers.
    fn say(&self, ui: &mut Ui) {
        let (cards, options, columns) = (self.cards.borrow(), self.options.get(), self.columns.get());
        let theme = self.theme.get();
        for (c, column) in self.now.borrow().iter().enumerate() {
            if let Some(count) = self.counts.get(c).and_then(Slot::get) {
                let (words, color) = columns[c].count(&theme, column.len());
                ui.set_text(count, &words);
                ui.set_text_color(count, color);
            }
            for (row, &i) in column.iter().enumerate() {
                let is_lifted = self.lift.borrow().as_ref().is_some_and(|lift| lift.key == cards[i].key);
                let words = place_words(&options, columns.get(c), row, column.len(), is_lifted);
                if let Some(node) = cards[i].node.get() {
                    ui.set_access(node, |a| a.value = AccessValue::Text(words));
                }
            }
        }
    }

    /// Makes the card `key` the one that Tab goes to.
    fn make_current(&self, ui: &mut Ui, key: &str) {
        self.current.replace(key.to_string());
        for card in &*self.cards.borrow() {
            if let Some(node) = card.node.get() {
                ui.set_tab_index(node, if card.key == key { 0 } else { -1 });
            }
        }
    }

    /// Forgets which card is lifted. It sinks where it is.
    fn forget_lift(&self) {
        if let Some(lift) = self.lift.take()
            && let Some((_, card)) = self.card(&lift.key)
        {
            self.change(&card, |look| (look.lift.aim, look.lean.aim) = (0., 0.));
        }
    }

    fn lift(&self, ui: &mut Ui, key: &str, hand: Option<(Point, Point)>) {
        let Some((_, card)) = self.card(key).filter(|_| self.lift.borrow().is_none()) else { return };
        let from = self.now.borrow().clone();
        self.lift.replace(Some(Lift { key: key.to_string(), from, hand }));
        self.change(&card, |look| look.lift.aim = 1.);
        self.show_hole(ui);
        self.say(ui);
        self.start(ui);
    }

    /// Puts the lifted card down where it would go, or all where it was before.
    fn put_down(&self, ui: &mut Ui, stays: bool) {
        let Some(lift) = self.lift.take() else { return };
        if !stays {
            self.now.replace(lift.from);
        }
        if let Some((_, card)) = self.card(&lift.key) {
            self.change(&card, |look| (look.lift.aim, look.lean.aim) = (0., 0.));
        }
        self.arrange(ui, false);
        self.say(ui);
        let order = O::of(self.now.borrow().clone());
        // A layout that was not tidy stays as it is until something moves.
        let is_other = tidy(self.value.get().columns(), self.count(), self.cards.borrow().len()) != *self.now.borrow();
        if is_other && self.value.put(order.clone()) {
            self.value.tell(ui, &self.on_change, order);
        }
    }

    /// Puts the card down that the keyboard has lifted, as the focus goes elsewhere.
    fn leave(&self, ui: &mut Ui, key: &str) {
        if self.lift.borrow().as_ref().is_some_and(|lift| lift.key == key && lift.hand.is_none()) {
            self.put_down(ui, true);
        }
    }

    fn count(&self) -> usize {
        self.panels.len().max(1)
    }

    /// Moves the lifted card to a column and a row.
    fn go_to(&self, ui: &mut Ui, column: usize, row: usize) {
        let lifted = self.lift.borrow().as_ref().and_then(|lift| self.card(&lift.key));
        let Some((i, _)) = lifted else { return };
        let mut next = self.now.borrow().clone();
        next.iter_mut().for_each(|column| column.retain(|&other| other != i));
        let Some(goal) = next.get_mut(column) else { return };
        goal.insert(row.min(goal.len()), i);
        if *self.now.borrow() != next {
            self.now.replace(next);
            self.arrange(ui, false);
            self.say(ui);
        }
    }

    fn drag(&self, ui: &mut Ui, node: NodeId, key: &str, event: DragEvent) {
        match event.phase {
            DragPhase::Start => {
                ui.stop_timer(node);
                self.has_moved.set(false);
                self.make_current(ui, key);
                // A card that the keyboard has lifted is put down by a press.
                self.put_down(ui, true);
                self.pressed.replace(Some((key.to_string(), event.pos)));
            }
            DragPhase::Move => {
                let from = self.pressed.borrow().as_ref().map(|(_, from)| *from);
                if let Some(from) = from
                    && (event.pos.x - from.x).hypot(event.pos.y - from.y) > START
                {
                    self.pressed.take();
                    let bounds = self.card(key).and_then(|(_, card)| ui.drawn_bounds(card.node.get()?));
                    if let Some(bounds) = bounds {
                        self.has_moved.set(true);
                        self.lift(ui, key, Some((point(from.x - bounds.x, from.y - bounds.y), event.pos)));
                    }
                }
                self.follow(ui, Some(event.pos));
            }
            DragPhase::End => {
                self.pressed.take();
                // The click that may follow comes at once.
                let me = self.me.clone();
                ui.after(node, Duration::ZERO, move |_, _| {
                    me.upgrade().into_iter().for_each(|me| me.has_moved.set(false));
                });
                if self.is_in_hand(key) {
                    self.follow(ui, Some(event.pos));
                    self.put_down(ui, true);
                }
            }
        }
    }

    /// Takes the card in the hand to `pos`, or to where the hand is after the page has scrolled.
    fn follow(&self, ui: &mut Ui, pos: Option<Point>) {
        let held = match &mut *self.lift.borrow_mut() {
            Some(Lift { key, hand: Some((grab, at)), .. }) => {
                *at = pos.unwrap_or(*at);
                Some((key.clone(), *grab, *at))
            }
            _ => None,
        };
        let Some((key, grab, at)) = held else { return };
        let Some((i, card)) = self.card(&key) else { return };
        let (Some(field), Some(home)) = (self.field.get(), card.home.get()) else { return };
        let Some(bounds) = ui.drawn_bounds(field) else { return };
        let (x, y) = (at.x - bounds.x, at.y - bounds.y - grab.y);
        self.change(&card, |look| {
            look.x = Spring::at(if O::IS_LIST { home.x } else { x - grab.x });
            look.y = Spring::at(y);
        });
        let (wide, _) = self.column(0);
        let column = if O::IS_LIST { 0 } else { ((x / (wide + GAP)).max(0.) as usize).min(self.count() - 1) };
        // It goes under those whose middle its upper edge is past, as they lie without it.
        let mut top = Self::room().1;
        let mut row = 0;
        for &other in self.now.borrow()[column].iter().filter(|&&other| other != i) {
            let height = self.cards.borrow()[other].size.get().map_or(0., |size| size.h);
            row += usize::from(y > top + height / 2.);
            top += height + APART;
        }
        self.go_to(ui, column, row);
        self.start(ui);
        if is_near_edge(ui, field, at) && !self.follows.replace(true) {
            let me = self.me.clone();
            ui.after(field, FOLLOW, move |ui, field| {
                let Some(me) = me.upgrade() else { return };
                me.follows.set(false);
                let at = me.lift.borrow().as_ref().and_then(|lift| lift.hand).map(|(_, at)| at);
                if at.is_some_and(|at| scroll_near_edges(ui, field, at)) {
                    me.follow(ui, None);
                }
            });
        }
    }

    fn key(&self, ui: &mut Ui, key: &Key) -> bool {
        let current = self.current.borrow().clone();
        let Some((i, card)) = self.card(&current) else { return false };
        // The keys of a field on a card are for that alone.
        if ui.focused().is_none() || ui.focused() != card.node.get() || key.control || key.command || key.option {
            return false;
        }
        let Some((column, row)) = place_of(&self.now.borrow(), i) else { return false };
        let is_lifted = self.lift.borrow().is_some();
        let lengths: Vec<usize> = self.now.borrow().iter().map(Vec::len).collect();
        let to = match key.name.as_str() {
            "space" => {
                if is_lifted {
                    self.put_down(ui, true)
                } else {
                    self.lift(ui, &current, None);
                    // A press may have given it the focus. From now on the focus shows, and its end is heard of.
                    card.node.get().into_iter().for_each(|node| ui.focus_visible(node));
                }
                return true;
            }
            "enter" if is_lifted => {
                self.put_down(ui, true);
                return true;
            }
            "escape" if is_lifted => {
                self.put_down(ui, false);
                return true;
            }
            "up" => (column, row.saturating_sub(1)),
            "down" => (column, (row + 1).min(lengths[column] - 1)),
            "home" => (column, 0),
            "end" => (column, lengths[column] - 1),
            // A lifted card goes to an empty column too.
            "left" => ((0..column).rev().find(|&c| is_lifted || lengths[c] > 0).unwrap_or(column), row),
            "right" => ((column + 1..lengths.len()).find(|&c| is_lifted || lengths[c] > 0).unwrap_or(column), row),
            _ => return false,
        };
        if is_lifted {
            self.go_to(ui, to.0, to.1);
            ui.layout();
            card.node.get().into_iter().for_each(|node| ui.reveal(node));
            return true;
        }
        let next = {
            let now = self.now.borrow();
            let cards = self.cards.borrow();
            now[to.0].get(to.1.min(lengths[to.0].saturating_sub(1))).map(|&i| cards[i].clone())
        };
        if let Some(next) = next {
            self.make_current(ui, &next.key);
            next.node.get().into_iter().for_each(|node| ui.focus_visible(node));
        }
        true
    }

    fn sized(&self, ui: &mut Ui, key: &str, size: Size) {
        let Some((_, card)) = self.card(key) else { return };
        // A board of another width is laid out anew. A card that grows has the others make room.
        let had = card.size.replace(Some(size));
        if had != Some(size) {
            self.arrange(ui, had.is_some_and(|had| had.w != size.w));
        }
    }

    /// Gives the cards the width that the columns of the board have now.
    fn widen(&self, ui: &mut Ui) {
        let wide = (self.column(0).0 - 2. * Self::room().0).max(0.);
        for card in &*self.cards.borrow() {
            if let Some(node) = card.node.get() {
                ui.set_style(node, |s| s.size.width = Dimension::Length(wide));
            }
        }
    }
}

impl<O: Order> Lasting for Board<O> {
    fn fits(&self, next: &Self) -> bool {
        self.value.fits(&next.value) && self.panels.len() == next.panels.len()
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.on_change.go_on(&next.on_change);
        let old = self.cards.replace(next.cards.take());
        for card in &*self.cards.borrow() {
            if let Some(was) = old.iter().find(|was| was.key == card.key) {
                card.size.set(was.size.get());
                card.home.set(was.home.get());
                card.look.set(was.look.get());
            }
        }
        let keys = |cards: &[Rc<Card>]| cards.iter().map(|card| card.key.clone()).collect::<Vec<_>>();
        let has_others = keys(&old) != keys(&self.cards.borrow());
        self.columns.take(&next.columns);
        let anew = self.theme.go_on(&next.theme) | self.options.go_on(&next.options) | has_others;
        self.value.go_on(ui, self, &next.value, false);
        if has_others {
            // What is lifted is one of the cards that were.
            self.forget_lift();
            self.now.replace(tidy(self.value.get().columns(), self.count(), self.cards.borrow().len()));
            old.iter().filter(|was| self.card(&was.key).is_some()).for_each(|was| was.home.set(None));
        }
        self.widen(ui);
        let current = self.current.borrow().clone();
        let current =
            if self.card(&current).is_some() { current } else { first(&self.now.borrow(), &self.cards.borrow()) };
        self.make_current(ui, &current);
        self.say(ui);
        if anew {
            self.arrange(ui, false);
        }
    }
}

impl<O: Order> Show<O> for Board<O> {
    fn show(&self, ui: &mut Ui, order: O) {
        self.forget_lift();
        self.now.replace(tidy(order.columns(), self.count(), self.cards.borrow().len()));
        self.arrange(ui, false);
        self.say(ui);
    }
}

/// The key of the first card, which Tab goes to at first.
fn first(columns: &Columns, cards: &[Rc<Card>]) -> String {
    columns.iter().flatten().next().map(|&i| cards[i].key.clone()).unwrap_or_default()
}

/// The place of a card in words: "Doing, 2 of 3".
fn place_words(options: &BoardOptions, column: Option<&BoardColumn>, row: usize, count: usize, lifted: bool) -> String {
    let mut words = Vec::new();
    if lifted {
        words.push(options.lifted.clone());
    }
    words.extend(column.map(|column| column.name.clone()));
    words.push(format!("{} {} {count}", row + 1, options.of));
    words.join(", ")
}

fn panel_color(theme: &Theme, is_goal: bool) -> Color {
    theme.text.opacity(if is_goal { 0.085 } else { 0.045 })
}

/// The shadow of a card that is so far lifted.
pub(crate) fn shadow(lift: f32) -> Shadow {
    let color = Color::BLACK.opacity(0.07 + 0.17 * lift.min(1.));
    Shadow::new(color, point(0., 1. + 13. * lift), 3. + 27. * lift, -4. * lift)
}

/// Six dots, by which a row is taken.
fn paint_grip(c: &mut Canvas, ink: Color) {
    let middle = point(c.size.w / 2., c.size.h / 2.);
    for (x, y) in [(-1., -1.), (1., -1.), (-1., 0.), (1., 0.), (-1., 1.), (1., 1.)] {
        let at = organza::Rect::new(middle.x + x * 3. - 1.5, middle.y + y * 5.5 - 1.5, 3., 3.);
        c.rounded_rect(at, organza::Corners::all(1.5), ink);
    }
}

impl Theme {
    /// Cards in columns, such as what is to do, in work and done, that the user moves from one to another. `layout` says
    /// which cards are in each column and in which order, by their place in `cards`: give it a [`Value`] to move them from
    /// outside. A card is lifted as the pointer pulls it and leans with it, and the others make room; when it is put down,
    /// `on_change` is called with the new layout. A card that the layout leaves out comes at the end of the first column.
    ///
    /// The board is one stop of Tab. The arrow keys go from card to card, Space lifts one, the arrow keys move it then,
    /// Space puts it down and Escape puts it back. It is as wide as its parent, and as high as its longest column: put it
    /// in a view that scrolls when that may be too small for it, which a card near to the edge then scrolls.
    ///
    /// ```
    /// use organza::text;
    /// use organza_widgets::{BoardCard, BoardOptions, Theme};
    ///
    /// let cards = ["Plan the trip", "Book the train"].map(|name| BoardCard::new(name, text(name)));
    /// let columns = ["To do", "Doing", "Done"];
    /// let layout = vec![vec![1], vec![0], vec![]];
    /// let board = Theme::light().board(columns, cards, layout, &BoardOptions::default(), |_, layout| {
    ///     println!("{layout:?}");
    /// });
    /// # let _ = board;
    /// ```
    pub fn board<C: Into<BoardColumn>>(
        &self,
        columns: impl IntoIterator<Item = C>,
        cards: impl IntoIterator<Item = BoardCard>,
        layout: impl Into<Value<Vec<Vec<usize>>>>,
        options: &BoardOptions,
        on_change: impl FnMut(&mut Ui, Vec<Vec<usize>>) + 'static,
    ) -> El {
        let columns = columns.into_iter().map(Into::into).collect();
        self.any_board(columns, cards.into_iter().collect(), layout.into(), options, Callback::new(on_change))
    }

    /// A list that the user puts in order: songs, steps, what matters most. `order` gives the place in `items` of each
    /// row from the top. A row is pulled by the dots at its left, or moved with the keys as in a [`Theme::board`], and
    /// `on_change` is called with the new order when it is put down. It is as wide as its parent.
    ///
    /// ```
    /// use organza::text;
    /// use organza_widgets::{BoardCard, BoardOptions, Theme};
    ///
    /// let songs = ["Clair de lune", "Gymnopédie", "Arabesque"].map(|name| BoardCard::new(name, text(name)));
    /// let list = Theme::light().sortable(songs, vec![0, 1, 2], &BoardOptions::default(), |_, order| {
    ///     println!("{order:?}");
    /// });
    /// # let _ = list;
    /// ```
    pub fn sortable(
        &self,
        items: impl IntoIterator<Item = BoardCard>,
        order: impl Into<Value<Vec<usize>>>,
        options: &BoardOptions,
        on_change: impl FnMut(&mut Ui, Vec<usize>) + 'static,
    ) -> El {
        self.any_board(Vec::new(), items.into_iter().collect(), order.into(), options, Callback::new(on_change))
    }

    fn any_board<O: Order>(
        &self,
        columns: Vec<BoardColumn>,
        given: Vec<BoardCard>,
        value: Value<O>,
        options: &BoardOptions,
        on_change: Callback<O>,
    ) -> El {
        let mut cards: Vec<Rc<Card>> = Vec::new();
        let mut contents = Vec::new();
        for BoardCard { name, child, on_open } in given {
            let nth = contents.iter().filter(|(other, _): &&(String, El)| *other == name).count();
            let key = if nth == 0 { name.clone() } else { format!("{name}\n{nth}") };
            cards.push(Rc::new(Card {
                key,
                node: Slot::default(),
                size: Cell::default(),
                home: Cell::default(),
                look: Cell::default(),
                drawn: Cell::default(),
                on_open,
            }));
            contents.push((name, child));
        }
        let slots = || columns.iter().map(|_| Slot::default()).collect::<Vec<_>>();
        let now = tidy(value.get().columns(), columns.len(), cards.len());
        let current = first(&now, &cards);
        let board = Rc::new_cyclic(|me| Board {
            theme: Given::new(self.clone()),
            options: Given::new(options.clone()),
            columns: Given::new(columns.clone()),
            cards: RefCell::new(cards.clone()),
            value: value.clone(),
            field: Slot::default(),
            hole: Slot::default(),
            panels: slots(),
            counts: slots(),
            width: Cell::new(0.),
            now: RefCell::new(now.clone()),
            lift: RefCell::default(),
            pressed: RefCell::default(),
            has_moved: Cell::new(false),
            current: RefCell::new(current.clone()),
            follows: Cell::new(false),
            moves: Moves::default(),
            on_change,
            me: me.clone(),
        });
        value.shown_by(&board);
        let shared = Local::of(&board);
        let (keys, widened) = (shared.clone(), shared.clone());
        let panels = columns.iter().enumerate().map(|(c, column)| {
            let (words, color) = column.count(self, now[c].len());
            let count = text(words).slot(&board.counts[c]).tabular_numbers().text_color(color);
            self.board_panel(column, count, options.width).slot(&board.panels[c])
        });
        let panels: Vec<El> = panels.collect();
        let hole = div()
            .slot(&board.hole)
            .access_hidden()
            .ignore_pointer()
            .absolute()
            .left(0.)
            .top(0.)
            .w(0.)
            .h(0.)
            .rounded(self.radius + 2.)
            .border(1.5)
            .border_color(self.focus.opacity(0.45))
            .bg(self.focus.opacity(0.08))
            .opacity(0.);
        let rows = cards.iter().zip(contents).enumerate().map(|(i, (card, (name, child)))| {
            let at = place_of(&now, i).unwrap_or_default();
            let words = place_words(options, columns.get(at.0), at.1, now[at.0].len(), false);
            let row = self.board_card::<O>(&shared, card, child);
            row.access_label(name)
                .access_value(AccessValue::Text(words))
                .access_help(&*options.help)
                .tab_index(if card.key == current { 0 } else { -1 })
        });
        let rows: Vec<El> = rows.collect();
        let count = columns.len() as f32;
        let least = if O::IS_LIST { 0. } else { count * (options.width + GAP) - GAP };
        div()
            .local(&shared)
            .slot(&board.field)
            .role(Role::List)
            .relative()
            .w_full()
            .min_w(least)
            .flex_row()
            .gap(GAP)
            .text_size(self.text_size)
            .text_color(self.text)
            .disabled_opacity(DISABLED)
            .on_key(move |ui, _, key| keys.get().key(ui, key))
            .children(panels)
            .child(hole)
            .children(rows)
            .child(on_width(move |ui, width| {
                let board = widened.get();
                board.width.set(width);
                board.widen(ui);
                board.arrange(ui, true);
            }))
    }

    fn board_panel(&self, column: &BoardColumn, count: El, width: f32) -> El {
        let small = self.text_size * SMALL;
        let dot = column.tint.map(|tint| div().flex_shrink_0().size(8.).rounded_full().bg(tint));
        let head = div()
            .h(HEAD)
            .px(INSET + 4.)
            .flex_row()
            .items_center()
            .gap(8.)
            .children(dot)
            .child(text(&*column.name).truncate().text_size(small).font_weight(FONT_SEMIBOLD))
            .child(count.flex_shrink_0().text_size(small));
        div()
            .flex_1()
            .min_w(width)
            .rounded(self.radius + INSET)
            .bg(panel_color(self, false))
            .transition(Timing::ease(Duration::from_millis(160), organza::Curve::Out))
            .child(head)
    }

    fn board_card<O: Order>(&self, shared: &Local<Rc<Board<O>>>, card: &Card, child: El) -> El {
        let [dragged, opened, sized, left] = [(); 4].map(|()| (shared.clone(), card.key.clone()));
        let drag = move |ui: &mut Ui, node, event| dragged.0.get().drag(ui, node, &dragged.1, event);
        let row = div()
            .key(&*card.key)
            .slot(&card.node)
            .role(Role::ListItem)
            .absolute()
            .left(0.)
            .top(0.)
            .rounded(self.radius + 2.)
            .border(1.)
            .border_color(self.border.opacity(0.7))
            .bg(self.surface)
            .shadows(shadow(0.))
            .focusable()
            .focus_ring(self.focus, 2., 1.)
            .on_focus_visible(move |ui, _, on| {
                if !on {
                    left.0.get().leave(ui, &left.1);
                }
            })
            .on_click(move |ui, _| {
                let board = opened.0.get();
                if let Some((_, card)) = board.card(&opened.1).filter(|_| !board.has_moved.take())
                    && let Some(open) = &card.on_open
                {
                    open.call(ui, ());
                }
            });
        let row = if O::IS_LIST {
            let ink = self.muted.opacity(0.8);
            let grip = canvas(move |c: &mut Canvas| paint_grip(c, ink));
            let grip = grip.access_hidden().flex_shrink_0().w(22.).h(28.).cursor(Cursor::Grab).on_drag(drag);
            row.flex_row().items_center().gap(6.).pl(6.).pr(12.).py(8.).child(grip)
        } else {
            row.cursor(Cursor::Grab).flex_col().p(12.).on_drag(drag)
        };
        let body = if O::IS_LIST { div().flex_1().min_w_0().child(child) } else { child };
        row.child(body).child(on_size(move |ui, size| sized.0.get().sized(ui, &sized.1, size)))
    }
}

#[cfg(test)]
mod tests {
    use organza::{Rect, View};

    use super::*;
    use crate::test_support::*;

    const HEIGHTS: [f32; 5] = [30., 60., 30., 40., 30.];

    fn cards() -> Vec<BoardCard> {
        HEIGHTS.iter().enumerate().map(|(i, h)| BoardCard::new(format!("card {i}"), div().h(*h))).collect()
    }

    fn layout() -> Columns {
        vec![vec![0, 1, 2], vec![3], vec![]]
    }

    fn board(value: &Value<Columns>, log: &Log<Columns>) -> El {
        let options = BoardOptions { width: 100., ..Default::default() };
        Theme::light().board(["To do", "Doing", "Done"], cards(), value, &options, logging(log))
    }

    /// A board of three columns on a page that is 400 px wide.
    fn film(reduced: bool) -> (Film, Value<Columns>, Log<Columns>) {
        let (value, log) = (Value::new(layout()), Log::default());
        let mut film = Film::with_motion(board(&value, &log), reduced);
        film.rest();
        (film, value, log)
    }

    fn card(ui: &Ui, name: &str) -> NodeId {
        ui.access_tree().into_iter().find(|n| n.label == name).expect("the card").id
    }

    fn at(film: &Film, i: usize) -> Rect {
        let field = film.ui.drawn_bounds(widget(&film.ui)).unwrap();
        let bounds = film.ui.drawn_bounds(card(&film.ui, &format!("card {i}"))).unwrap();
        Rect::new(bounds.x - field.x, bounds.y - field.y, bounds.w, bounds.h)
    }

    fn said(film: &Film, i: usize) -> String {
        match film.ui.access(card(&film.ui, &format!("card {i}"))).unwrap().value.clone() {
            AccessValue::Text(words) => words,
            _ => String::new(),
        }
    }

    /// The height of a card with something so high on it.
    fn tall(i: usize) -> f32 {
        HEIGHTS[i] + 26.
    }

    #[test]
    fn a_layout_has_each_card_once() {
        assert_eq!(tidy(vec![vec![2, 2, 9], vec![0, 2]], 3, 4), [vec![2, 1, 3], vec![0], vec![]]);
        assert_eq!(tidy(vec![vec![0], vec![1], vec![2]], 2, 3), [vec![0, 2], vec![1]]);
        assert_eq!(tidy(vec![], 0, 0), [Vec::new()]);
    }

    #[test]
    fn cards_lie_under_each_other_in_their_columns() {
        let (film, ..) = film(false);
        let wide = (film.ui.layout_size(widget(&film.ui)).unwrap().w - 2. * GAP) / 3.;
        assert_eq!(at(&film, 0), Rect::new(INSET, HEAD, wide - 2. * INSET, tall(0)));
        assert_eq!(at(&film, 1).y, HEAD + tall(0) + APART);
        assert_eq!(at(&film, 2).y, HEAD + tall(0) + tall(1) + 2. * APART);
        assert_eq!((at(&film, 3).x, at(&film, 3).y), (wide + GAP + INSET, HEAD));
        // The one that the layout leaves out.
        assert_eq!(at(&film, 4).y, at(&film, 2).y + tall(2) + APART);
        let height = film.ui.layout_size(widget(&film.ui)).unwrap().h;
        assert_eq!(height, at(&film, 4).y + tall(4) + INSET);
        assert_eq!((said(&film, 1).as_str(), said(&film, 3).as_str()), ("To do, 2 of 4", "Doing, 1 of 1"));
        assert!(!film.ui.wants_frame());
    }

    fn drag_from(film: &mut Film, i: usize) -> Point {
        let from = centre(&film.ui, card(&film.ui, &format!("card {i}")));
        press(&mut film.ui, from);
        from
    }

    #[test]
    fn a_card_goes_with_the_hand_and_the_others_make_room() {
        for reduced in [false, true] {
            let (mut film, value, log) = film(reduced);
            let start = at(&film, 0);
            let from = drag_from(&mut film, 0);
            move_to(&mut film.ui, point(from.x + 3., from.y));
            film.go(0.1);
            assert_eq!(at(&film, 0), start, "it is not lifted yet");
            // Its upper edge comes past the middle of the next one.
            let down = tall(1) / 2.;
            move_to(&mut film.ui, point(from.x, from.y + down - 1.));
            film.go(1.);
            assert_eq!(at(&film, 1).y, start.bottom() + APART);
            move_to(&mut film.ui, point(from.x, from.y + down + 9.));
            film.go(1.);
            let moved = at(&film, 0);
            assert!((moved.y + moved.h / 2. - (start.y + start.h / 2. + down + 9.)).abs() < 0.1);
            assert!(moved.w > start.w, "it is lifted");
            assert_eq!(at(&film, 1).y, HEAD);
            assert_eq!((said(&film, 0).as_str(), log.borrow().len()), ("Lifted, To do, 2 of 4", 0));
            assert!(!film.ui.wants_frame(), "a hand that is still asks for no frame");
            release(&mut film.ui, point(from.x, from.y + down + 9.));
            film.rest();
            assert_eq!(at(&film, 0), Rect { y: HEAD + tall(1) + APART, ..start });
            let next = vec![vec![1, 0, 2, 4], vec![3], vec![]];
            assert_eq!((log.borrow().as_slice(), value.get()), ([next.clone()].as_slice(), next));
        }
    }

    #[test]
    fn it_goes_to_another_column_and_to_an_empty_one() {
        let (mut film, value, log) = film(false);
        let wide = at(&film, 3).x - at(&film, 0).x;
        let from = drag_from(&mut film, 1);
        move_to(&mut film.ui, point(from.x + 2. * wide, from.y));
        film.go(0.5);
        assert_eq!(said(&film, 1), "Lifted, Done, 1 of 1");
        move_to(&mut film.ui, point(from.x + wide, from.y - 200.));
        film.go(0.5);
        assert_eq!(said(&film, 1), "Lifted, Doing, 1 of 2");
        assert_eq!(at(&film, 3).y, HEAD + tall(1) + APART);
        // Beside the board the nearest column counts.
        release(&mut film.ui, point(from.x + 9. * wide, from.y));
        film.rest();
        assert_eq!(value.get(), [vec![0, 2, 4], vec![3], vec![1]]);
        assert_eq!((log.borrow().len(), said(&film, 1).as_str()), (1, "Done, 1 of 1"));
    }

    #[test]
    fn a_column_warns_when_it_has_more_cards_than_it_should() {
        let columns = [BoardColumn::new("To do"), BoardColumn::new("Doing").most(1)];
        let value = Value::new(vec![vec![0, 1, 2, 4], vec![3]]);
        let options = BoardOptions { width: 100., ..Default::default() };
        let theme = Theme::light();
        let mut film = Film::of(theme.board(columns, cards(), &value, &options, |_, _| {}));
        film.rest();
        let warns = |film: &Film| !film.drawn(|i| i.color == theme.warning.pack_premul()).is_empty();
        let count = |film: &Film| {
            let panel = child(&film.ui, widget(&film.ui), 1);
            let count = child(&film.ui, child(&film.ui, panel, 0), 1);
            film.ui.text(count).map(str::to_string)
        };
        assert_eq!((count(&film).as_deref(), warns(&film)), (Some("1/1"), false));
        value.set(&mut film.ui, vec![vec![1, 2, 4], vec![3, 0]]);
        film.rest();
        assert_eq!((count(&film).as_deref(), warns(&film)), (Some("2/1"), true));
    }

    #[test]
    fn escape_puts_it_back_and_the_hand_moves_nothing_then() {
        let (mut film, value, log) = film(false);
        let start = at(&film, 0);
        let from = drag_from(&mut film, 0);
        move_to(&mut film.ui, point(from.x + 130., from.y));
        film.go(0.3);
        assert!(key(&mut film.ui, "escape"));
        move_to(&mut film.ui, point(from.x + 200., from.y));
        film.go(0.1);
        release(&mut film.ui, point(from.x + 200., from.y));
        film.rest();
        assert_eq!((at(&film, 0), value.get(), log.borrow().len()), (start, layout(), 0));
    }

    #[test]
    fn a_press_opens_a_card_and_a_pull_does_not() {
        let log = Log::default();
        let opened = logging(&log);
        let mut opened = Some(opened);
        let cards = cards().into_iter().enumerate().map(|(i, card)| match i {
            0 => {
                let mut opened = opened.take().unwrap();
                card.on_open(move |ui| opened(ui, "open"))
            }
            _ => card,
        });
        let cards: Vec<_> = cards.collect();
        let el = Theme::light().board(["A", "B"], cards, layout(), &BoardOptions::default(), |_, _| {});
        let mut film = Film::of(el);
        let node = card(&film.ui, "card 0");
        click_on(&mut film.ui, node);
        assert_eq!(log.borrow().len(), 1);
        let from = drag_from(&mut film, 0);
        move_to(&mut film.ui, point(from.x, from.y + 9.));
        release(&mut film.ui, point(from.x, from.y + 9.));
        film.rest();
        assert_eq!(log.borrow().len(), 1, "it was moved");
        tab(&mut film.ui);
        key(&mut film.ui, "enter");
        assert_eq!(log.borrow().len(), 2);
    }

    #[test]
    fn a_held_card_sinks_when_the_app_gives_other_cards() {
        let view = View::new(false, |&more: &bool, _: &View<bool>| {
            let cards = cards().into_iter().chain(more.then(|| BoardCard::new("card 5", div().h(20.))));
            Theme::light().board(["To do", "Doing", "Done"], cards, layout(), &BoardOptions::default(), |_, _| {})
        });
        let mut film = Film::of(view.el());
        film.rest();
        let from = drag_from(&mut film, 0);
        move_to(&mut film.ui, point(from.x, from.y + 20.));
        film.go(0.5);
        let shade = |film: &Film| film.ui.paint(card(&film.ui, "card 0")).unwrap().shadows.clone();
        assert_ne!(shade(&film), shadow(0.).into(), "it is lifted");
        view.update(&mut film.ui, |more| *more = true);
        film.go(0.1);
        release(&mut film.ui, point(from.x, from.y + 20.));
        film.rest();
        assert_eq!(shade(&film), shadow(0.).into());
        assert_eq!(said(&film, 0), "To do, 1 of 5");
    }

    #[test]
    fn a_row_that_is_let_go_beside_the_list_takes_no_press_away() {
        let log = Log::default();
        let cards = cards().into_iter().map(|card| {
            let mut opened = logging(&log);
            card.on_open(move |ui| opened(ui, "open"))
        });
        let list = Theme::light().sortable(cards, vec![0, 1, 2, 3, 4], &BoardOptions::default(), |_, _| {});
        let mut film = Film::of(div().w_full().child(div().w(200.).child(list)));
        film.rest();
        let row = card(&film.ui, "card 1");
        let from = point(20., centre(&film.ui, card(&film.ui, "card 0")).y);
        press(&mut film.ui, from);
        move_to(&mut film.ui, point(300., from.y + 5.));
        release(&mut film.ui, point(300., from.y + 5.));
        film.rest();
        film.go(0.);
        assert_eq!(film.ui.next_wake(), None);
        click_on(&mut film.ui, row);
        assert_eq!(log.borrow().len(), 1);
    }

    #[test]
    fn the_keys_go_from_card_to_card_and_move_one() {
        let (mut film, value, log) = film(false);
        let focused =
            |film: &Film| film.ui.focused().and_then(|id| film.ui.access(id).map(|a| a.label.clone().unwrap()));
        tab(&mut film.ui);
        assert_eq!(focused(&film).as_deref(), Some("card 0"));
        for (name, card) in [("down", 1), ("right", 3), ("right", 3), ("left", 0), ("end", 4), ("up", 2), ("home", 0)] {
            assert!(key(&mut film.ui, name));
            assert_eq!(focused(&film), Some(format!("card {card}")), "{name}");
        }
        key(&mut film.ui, "space");
        for (name, words) in [
            ("down", "Lifted, To do, 2 of 4"),
            ("end", "Lifted, To do, 4 of 4"),
            ("down", "Lifted, To do, 4 of 4"),
            ("right", "Lifted, Doing, 2 of 2"),
            ("right", "Lifted, Done, 1 of 1"),
        ] {
            key(&mut film.ui, name);
            assert_eq!(said(&film, 0), words);
        }
        key(&mut film.ui, "escape");
        assert_eq!((value.get(), said(&film, 0).as_str()), (layout(), "To do, 1 of 4"));
        for name in ["space", "right", "enter"] {
            key(&mut film.ui, name);
        }
        film.rest();
        assert_eq!(log.borrow().as_slice(), [vec![vec![1, 2, 4], vec![0, 3], vec![]]]);
        assert_eq!(focused(&film).as_deref(), Some("card 0"));
        tab(&mut film.ui);
        assert_eq!(focused(&film).as_deref(), Some("card 0"), "it is the only stop of Tab");
        film.rest();
        ["space", "left", "home"].iter().for_each(|name| _ = key(&mut film.ui, name));
        assert_eq!(said(&film, 0), "Lifted, To do, 1 of 4");
        film.ui.blur();
        film.rest();
        assert_eq!(value.get(), [vec![0, 1, 2, 4], vec![3], vec![]], "it is put down when the focus goes elsewhere");
        assert_eq!((said(&film, 0).as_str(), log.borrow().len()), ("To do, 1 of 4", 2));
    }

    #[test]
    fn cards_fly_to_where_the_app_puts_them() {
        let (mut film, value, log) = film(false);
        let from = at(&film, 0);
        value.set(&mut film.ui, vec![vec![1, 2], vec![3], vec![4, 0]]);
        film.go(0.1);
        let flying = at(&film, 0).x;
        assert!(film.rest() > 5);
        assert!(flying > from.x + 5. && flying < at(&film, 0).x - 5., "{flying}");
        assert_eq!((at(&film, 0).x, at(&film, 0).y), (at(&film, 4).x, HEAD + tall(4) + APART));
        assert!(log.borrow().is_empty());
    }

    #[test]
    fn a_list_is_put_in_order_by_its_dots() {
        let log = Log::default();
        let list = Theme::light().sortable(cards(), vec![0, 1, 2, 3, 4], &BoardOptions::default(), logging(&log));
        let mut film = Film::of(list);
        film.rest();
        let rows: Vec<_> = (0..5).map(|i| at(&film, i)).collect();
        assert_eq!((rows[0].x, rows[0].y), (0., 0.));
        let from = centre(&film.ui, card(&film.ui, "card 0"));
        press(&mut film.ui, from);
        move_to(&mut film.ui, point(from.x, from.y + 300.));
        film.go(0.2);
        assert_eq!(at(&film, 0), rows[0], "only the dots move a row");
        release(&mut film.ui, from);
        let from = point(20., from.y);
        press(&mut film.ui, from);
        move_to(&mut film.ui, point(from.x + 80., from.y + 600.));
        film.go(0.5);
        let lifted = at(&film, 0);
        assert!((lifted.x + lifted.w / 2. - rows[0].x - rows[0].w / 2.).abs() < 0.1, "it goes up and down alone");
        release(&mut film.ui, point(from.x + 80., from.y + 600.));
        film.rest();
        assert_eq!(log.borrow().as_slice(), [vec![1, 2, 3, 4, 0]]);
        assert_eq!(said(&film, 0), "5 of 5");
        assert_eq!(at(&film, 1).y, 0.);
    }

    #[test]
    fn a_card_near_the_edge_scrolls_the_view_around() {
        let value = Value::new(vec![(0..5).collect(), vec![], vec![]]);
        let log = Log::default();
        let mut film = Film::of(div().w_full().h(160.).overflow_y_scroll().child(board(&value, &log)));
        film.rest();
        let view = widget(&film.ui);
        let from = drag_from(&mut film, 0);
        let bottom = film.ui.drawn_bounds(view).unwrap().bottom();
        move_to(&mut film.ui, point(from.x, bottom - 4.));
        film.go(2.);
        let m = film.ui.scroll_metrics(view).unwrap();
        assert!(m.offset.y > 0. && (m.offset.y - (m.content.h - m.view.h)).abs() < 1., "{m:?}");
        assert_eq!(film.ui.next_wake(), None, "it stops at the end");
        release(&mut film.ui, point(from.x, bottom - 4.));
        film.rest();
        assert_eq!(value.get()[0].last(), Some(&0));
    }
}
