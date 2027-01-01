//! The tabs of what is open, such as documents, folders or pages: the user opens, closes and moves them.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use organza::{
    Canvas, Color, Cursor, DragEvent, DragPhase, El, IconId, Key, KeyModifiers, Lasting, Local, NodeId, Point,
    PointerButton, Role, Slot, Ui, canvas, div, icon, point, text,
};

use crate::callback::Callback;
use crate::choice::Choice;
use crate::effects::follow::{Moves, Spring, run};
use crate::outline::move_focus;
use crate::scroll_area::{keeps_in_view, reveal_in};
use crate::shortcut::cross;
use crate::value::Given;
use crate::{Theme, Value};

/// The most and the least width of a tab. When there is no room for the least ones, they scroll.
const WIDEST: f32 = 220.;
const LEAST: f32 = 88.;
/// The space between two tabs, and that before the words of one.
const GAP: f32 = 2.;
const EDGE: f32 = 12.;
/// The side of the box of the cross, and its space to the right edge.
const CROSS: f32 = 18.;
const RIM: f32 = 6.;
/// The width of the dot of a tab with changes.
const DOT: f32 = 7.;
const ICON: f32 = 16.;
/// How far the pointer goes before a press on a tab moves it.
const SLACK: f32 = 5.;
/// How fast the others make room, in radians a second.
const QUICK: f32 = 28.;

/// A tab of a [`Theme::tab_strip`].
#[derive(Clone, Debug, PartialEq)]
pub struct StripTab {
    name: String,
    icon: Option<IconId>,
    hint: String,
    is_changed: bool,
    is_pinned: bool,
}

impl StripTab {
    /// A tab with `name` on it, which is cut when it is long.
    pub fn new(name: impl Into<String>) -> StripTab {
        StripTab { name: name.into(), icon: None, hint: String::new(), is_changed: false, is_pinned: false }
    }

    /// Puts a picture before the name.
    pub fn icon(mut self, icon: IconId) -> StripTab {
        self.icon = Some(icon);
        self
    }

    /// Shows more in a tooltip, such as the whole path of a file.
    pub fn hint(mut self, hint: impl Into<String>) -> StripTab {
        self.hint = hint.into();
        self
    }

    /// Shows whether it has changes that are not saved: a dot in the place of the cross, until the pointer comes.
    pub fn changed(mut self, changed: bool) -> StripTab {
        self.is_changed = changed;
        self
    }

    /// Keeps it open: it has no cross, and it moves only among the other pinned ones. Put these first.
    pub fn pinned(mut self, pinned: bool) -> StripTab {
        self.is_pinned = pinned;
        self
    }
}

impl From<&str> for StripTab {
    fn from(name: &str) -> StripTab {
        StripTab::new(name)
    }
}

impl From<String> for StripTab {
    fn from(name: String) -> StripTab {
        StripTab::new(name)
    }
}

/// What the user did on a [`Theme::tab_strip`]. A tab is named by its place in the list that the app gave.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TabAct {
    /// Chose the tab. It shows so already.
    Open(usize),
    /// Asked to close the tab. It is there until the app takes it away.
    Close(usize),
    /// Moved the tab to the place `to` that it has afterwards.
    Move {
        /// Where the tab was.
        from: usize,
        /// Where it is to be.
        to: usize,
    },
    /// Asked for a new tab.
    Add,
    /// Pressed the right button on the tab at this point of the window, for [`Theme::open_menu`].
    Menu(usize, Point),
}

impl TabAct {
    /// Does it to the app's own list of what is open, and to the place of the chosen one in that. After the chosen one is closed
    /// the next one is chosen, or the last. [`TabAct::Add`] and [`TabAct::Menu`] change nothing here.
    ///
    /// ```
    /// use organza_widgets::TabAct;
    ///
    /// let (mut open, mut chosen) = (vec!["a", "b", "c"], 2);
    /// TabAct::Move { from: 2, to: 0 }.apply(&mut open, &mut chosen);
    /// assert_eq!((&open[..], chosen), (&["c", "a", "b"][..], 0));
    /// TabAct::Close(0).apply(&mut open, &mut chosen);
    /// assert_eq!((&open[..], chosen), (&["a", "b"][..], 0));
    /// ```
    pub fn apply<T>(&self, tabs: &mut Vec<T>, chosen: &mut usize) {
        match *self {
            TabAct::Open(index) if index < tabs.len() => *chosen = index,
            TabAct::Close(index) if index < tabs.len() => {
                tabs.remove(index);
                if *chosen > index || *chosen == tabs.len() {
                    *chosen = chosen.saturating_sub(1);
                }
            }
            TabAct::Move { from, to } if from.max(to) < tabs.len() => {
                let tab = tabs.remove(from);
                tabs.insert(to, tab);
                *chosen = match *chosen {
                    at if at == from => to,
                    at if from < at && at <= to => at - 1,
                    at if to <= at && at < from => at + 1,
                    at => at,
                };
            }
            _ => {}
        }
    }
}

/// The words of a [`Theme::tab_strip`]. They are English by default.
#[derive(Clone, Debug, PartialEq)]
pub struct StripOptions {
    /// What a screen reader calls the button that asks for a new tab: "New tab". Without it there is no button.
    pub add: Option<String>,
    /// What a screen reader calls the cross: "Close".
    pub close: String,
    /// What a screen reader says of a tab with changes: "Not saved".
    pub changed: String,
}

impl Default for StripOptions {
    fn default() -> StripOptions {
        StripOptions { add: Some("New tab".into()), close: "Close".into(), changed: "Not saved".into() }
    }
}

/// A tab that the pointer carries.
#[derive(Clone, Copy)]
struct Held {
    from: usize,
    to: usize,
    /// Where the pointer took it.
    x: f32,
    moves: bool,
}

struct Strip {
    tabs: Given<Vec<StripTab>>,
    /// The boxes of the tabs, each with its cross.
    boxes: Given<Vec<Slot>>,
    chosen: Value<usize>,
    held: RefCell<Option<Held>>,
    /// The tab that gets the focus when the tabs are drawn next. Without a number it is the chosen one.
    refocus: Cell<Option<Option<usize>>>,
    /// How far each tab is drawn from its place.
    shifts: RefCell<Vec<Spring>>,
    moves: Moves,
    on_act: Callback<TabAct>,
}

impl Strip {
    /// Tells the app what the user did.
    fn act(&self, ui: &mut Ui, act: TabAct) {
        self.chosen.tell(ui, &self.on_act, act);
    }

    fn node(&self, index: usize) -> Option<NodeId> {
        self.boxes.get().get(index).and_then(Slot::get)
    }

    /// The first place that the tab `index` can have, and the one after the last: pinned ones stay before the others.
    fn range(&self, index: usize) -> (usize, usize) {
        let tabs = self.tabs.get();
        let pinned = tabs.iter().take_while(|tab| tab.is_pinned).count();
        if index < pinned { (0, pinned) } else { (pinned, tabs.len()) }
    }

    /// Asks to close the tab, unless it is pinned.
    fn close(self: &Rc<Self>, ui: &mut Ui, index: usize) -> bool {
        let closes = self.tabs.get().get(index).is_some_and(|tab| !tab.is_pinned);
        if closes {
            self.keep_focus(ui, None);
            self.act(ui, TabAct::Close(index));
        }
        closes
    }

    /// Whether the focus is on a tab.
    fn has_focus(&self, ui: &Ui) -> bool {
        let boxes = self.boxes.get();
        let mut faces = boxes.iter().filter_map(|cell| ui.children(cell.get()?).first().copied());
        ui.focused().is_some_and(|focused| faces.any(|face| face == focused))
    }

    /// Notes that the tab at `to`, or else the chosen one, gets the focus once the app has drawn the tabs again. Only
    /// when it is on one of them now.
    fn keep_focus(&self, ui: &Ui, to: Option<usize>) {
        self.refocus.set(self.has_focus(ui).then_some(to));
    }

    fn key(self: &Rc<Self>, ui: &mut Ui, index: usize, key: &Key) -> bool {
        if key.name == "escape" {
            return self.let_go(ui);
        }
        let shift = KeyModifiers { shift: true, ..Default::default() };
        match key.name.as_str() {
            // The key that a Mac calls Delete is Backspace.
            "delete" | "backspace" if key.modifiers() == Default::default() => self.close(ui, index),
            "left" | "right" if key.modifiers() == shift => {
                let (first, end) = self.range(index);
                let to = if key.name == "left" { index.checked_sub(1) } else { Some(index + 1) };
                if let Some(to) = to.filter(|to| (first..end).contains(to)) {
                    self.keep_focus(ui, Some(to));
                    self.act(ui, TabAct::Move { from: index, to });
                }
                true
            }
            _ => false,
        }
    }

    /// Puts a tab that is carried back. Returns whether there was one.
    fn let_go(self: &Rc<Self>, ui: &mut Ui) -> bool {
        let was = self.held.take().filter(|held| held.moves);
        if let Some(Held { from, .. }) = was {
            self.lift(ui, from, 0);
            self.shifts.borrow_mut().iter_mut().for_each(|shift| shift.aim = 0.);
            self.glide(ui);
        }
        was.is_some()
    }

    fn lift(&self, ui: &mut Ui, index: usize, z: i16) {
        if let Some(node) = self.node(index) {
            ui.set_z_index(node, z);
        }
    }

    /// Draws the tab `index` as far from its place as it is now.
    fn draw(&self, ui: &mut Ui, index: usize) {
        let shift = self.shifts.borrow().get(index).map_or(0., |shift| shift.now);
        if let Some(node) = self.node(index) {
            ui.set_paint(node, |p| p.transform.translate = point(shift, 0.));
        }
    }

    /// Moves the tabs to where they are to be drawn.
    fn glide(self: &Rc<Self>, ui: &mut Ui) {
        let Some(row) = self.node(0).and_then(|first| ui.parent(first)) else { return };
        let strip = self.clone();
        run(ui, row, &self.moves, move |ui, _, secs| {
            let count = strip.shifts.borrow().len();
            let mut more = false;
            for index in 0..count {
                {
                    let shift = &mut strip.shifts.borrow_mut()[index];
                    match secs {
                        Some(secs) => shift.step(secs, QUICK, 1.),
                        None => shift.jump(),
                    }
                    more |= !shift.rests(0.3);
                }
                strip.draw(ui, index);
            }
            more
        });
    }

    /// One step of a drag of the tab `index`. Returns whether the tab has moved, so that its release is no click.
    fn drag(self: &Rc<Self>, ui: &mut Ui, index: usize, e: DragEvent) -> bool {
        match e.phase {
            DragPhase::Start => {
                self.held.replace(Some(Held { from: index, to: index, x: e.pos.x, moves: false }));
                false
            }
            DragPhase::Move => {
                // Escape has let it go.
                let Some(mut held) = self.held.take() else { return false };
                let by = e.pos.x - held.x;
                if !held.moves && by.abs() >= SLACK {
                    held.moves = true;
                    self.lift(ui, held.from, 1);
                }
                if held.moves {
                    self.carry(ui, &mut held, by);
                }
                self.held.replace(Some(held));
                held.moves
            }
            DragPhase::End => {
                let Some(held) = self.held.take().filter(|held| held.moves) else { return false };
                self.put_down(ui, held);
                true
            }
        }
    }

    /// Draws the held tab `by` from its place, and has the others make room where it would go.
    fn carry(self: &Rc<Self>, ui: &mut Ui, held: &mut Held, by: f32) {
        let (first, end) = self.range(held.from);
        let place = |index: usize| self.node(index).and_then(|node| ui.bounds(node)).unwrap_or_default();
        let own = place(held.from);
        // It stays within the tabs that it can be among.
        let by = by.clamp(place(first).x - own.x, (place(end - 1).right() - own.right()).max(0.));
        let edge = if by < 0. { own.x } else { own.right() } + by;
        held.to = (first..held.from).find(|&i| edge < place(i).center().x).unwrap_or(held.from);
        if by > 0. {
            held.to = (held.from + 1..end).rev().find(|&i| edge > place(i).center().x).unwrap_or(held.from);
        }
        let room = own.w + GAP;
        for (i, shift) in self.shifts.borrow_mut().iter_mut().enumerate() {
            if i == held.from {
                *shift = Spring::at(by);
            } else {
                shift.aim = match i {
                    i if held.from < i && i <= held.to => -room,
                    i if held.to <= i && i < held.from => room,
                    _ => 0.,
                };
            }
        }
        self.draw(ui, held.from);
        self.glide(ui);
    }

    /// Leaves the held tab where it was carried to.
    fn put_down(self: &Rc<Self>, ui: &mut Ui, Held { from, to, .. }: Held) {
        self.lift(ui, from, 0);
        if from == to {
            self.shifts.borrow_mut().iter_mut().for_each(|shift| shift.aim = 0.);
            self.glide(ui);
            return;
        }
        let place = |index: usize| self.node(index).and_then(|node| ui.bounds(node)).unwrap_or_default();
        let (own, at) = (place(from), place(to));
        let goes_to = if to > from { at.right() - own.w } else { at.x };
        let drawn = own.x + self.shifts.borrow()[from].now;
        // The app puts the tabs in their new order before the next frame. All are in their places then but the one that
        // was let go, which goes the rest of its way.
        for (i, shift) in self.shifts.borrow_mut().iter_mut().enumerate() {
            *shift = if i == to { Spring::from(drawn - goes_to, 0.) } else { Spring::at(0.) };
        }
        (0..self.boxes.get().len()).for_each(|i| self.draw(ui, i));
        self.glide(ui);
        self.keep_focus(ui, Some(to));
        self.act(ui, TabAct::Move { from, to });
    }
}

impl Lasting for Strip {
    fn fits(&self, next: &Self) -> bool {
        self.chosen.fits(&next.chosen)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.on_act.go_on(&next.on_act);
        self.boxes.take(&next.boxes);
        let count = next.tabs.get().len();
        if self.tabs.go_on(&next.tabs) && self.held.borrow().is_some() {
            // The one in the hand may be another one now.
            self.let_go(ui);
        }
        self.shifts.borrow_mut().resize(count, Spring::at(0.));
        // The tab that had the focus may be gone, or have another place.
        if let Some(to) = self.refocus.take().filter(|_| ui.focused().is_none() || self.has_focus(ui)) {
            let cell = self.node(to.unwrap_or_else(|| next.chosen.get()));
            if let Some(face) = cell.and_then(|cell| ui.children(cell).first().copied()) {
                move_focus(ui, face);
            }
        }
    }
}

/// Two crossed lines.
fn plus(ink: Color) -> El {
    let draw = move |c: &mut Canvas| {
        let (w, h) = (c.size.w, c.size.h);
        c.line(point(0., h / 2.), point(w, h / 2.), 1.5, ink);
        c.line(point(w / 2., 0.), point(w / 2., h), 1.5, ink);
    };
    canvas(draw).size(12.)
}

impl Theme {
    /// The tabs of what is open, such as the documents of an editor or the
    /// folders of a file manager. It shows no pages itself: `on_act` tells the app what the user
    /// did, and the app changes its list, which [`TabAct::apply`] does for it, and draws the tabs again,
    /// in a [`View`](organza::View) say. For the few fixed parts of one page use [`Theme::tabs`].
    ///
    /// A press on a tab chooses it. Its cross, the middle button of the mouse
    /// and Delete close it, and a pull along the row or Shift with Left and Right moves it. Left,
    /// Right, Home and End choose another one. Tabs get narrower when there are many, and
    /// then scroll, with the chosen one in view. The strip is as high as a control, for a [`Theme::window_bar`].
    ///
    /// ```
    /// use organza::View;
    /// use organza_widgets::{StripOptions, StripTab, TabAct, Theme};
    ///
    /// let open = (vec!["notes.md".to_string(), "todo.md".to_string()], 0);
    /// let tabs = View::new(open, |(names, chosen), view| {
    ///     let tabs = names.iter().map(|name| StripTab::new(name.as_str()));
    ///     let act = view.on_value(|(names, chosen): &mut (Vec<String>, usize), act: TabAct| match act {
    ///         TabAct::Add => names.push("untitled".into()),
    ///         act => act.apply(names, chosen),
    ///     });
    ///     Theme::light().tab_strip(tabs, *chosen, &StripOptions::default(), act)
    /// });
    /// # let _ = tabs.el();
    /// ```
    pub fn tab_strip<T: Into<StripTab>>(
        &self,
        tabs: impl IntoIterator<Item = T>,
        chosen: impl Into<Value<usize>>,
        options: &StripOptions,
        on_act: impl FnMut(&mut Ui, TabAct) + 'static,
    ) -> El {
        let tabs: Vec<StripTab> = tabs.into_iter().map(Into::into).collect();
        let slots = || tabs.iter().map(|_| Slot::default()).collect::<Vec<_>>();
        let (faces, labels, boxes, row) = (slots(), slots(), slots(), Slot::default());
        let value: Value<usize> = chosen.into();
        let now = value.get();
        let strip = Rc::new(Strip {
            boxes: Given::new(boxes.clone()),
            chosen: value.clone(),
            held: RefCell::default(),
            refocus: Cell::default(),
            shifts: RefCell::new(vec![Spring::at(0.); tabs.len()]),
            moves: Moves::default(),
            on_act: Callback::new(on_act),
            tabs: Given::new(tabs),
        });
        let shared = Local::of(&strip);
        // The fill, its fill under the pointer, the edge and the ink of a tab that is not chosen and of the one that is.
        let clear = Color::TRANSPARENT;
        let look = [(clear, self.hover, clear, self.muted), (self.surface, self.surface, self.edge(), self.text)];
        let choice = Choice::new(
            self,
            boxes.len(),
            value,
            {
                let (faces, labels, boxes, row) = (faces.clone(), labels.clone(), boxes.clone(), row.clone());
                move |ui: &mut Ui, index: usize, on: bool| {
                    let (fill, hover, edge, ink) = look[usize::from(on)];
                    if let (Some(face), Some(label)) = (faces[index].get(), labels[index].get()) {
                        ui.set_bg(face, fill);
                        ui.set_hover(face, |h| h.bg = Some(hover));
                        ui.set_paint(face, |p| p.border_color = edge);
                        ui.set_text_color(label, ink);
                    }
                    if let (true, Some(row), Some(tab)) = (on, row.get(), boxes[index].get()) {
                        reveal_in(ui, row, tab);
                    }
                }
            },
            {
                let shared = shared.clone();
                move |ui: &mut Ui, index| shared.get().act(ui, TabAct::Open(index))
            },
        );
        let height = self.control_height();
        let cells: Vec<El> = strip
            .tabs
            .get()
            .iter()
            .enumerate()
            .map(|(i, tab)| {
                let (fill, hover, edge, ink) = look[usize::from(i == now)];
                let (keys, drags, presses, closes) = (shared.clone(), shared.clone(), shared.clone(), shared.clone());
                let dragged = choice.clone();
                let has_mark = !tab.is_pinned || tab.is_changed;
                let label = text(&*tab.name).slot(&labels[i]).truncate().min_w_0().text_color(ink);
                let face = div()
                    .slot(&faces[i])
                    .access_label(&*tab.name)
                    .when(tab.is_changed, |face| face.access_help(&*options.changed))
                    .cursor(Cursor::Pointer)
                    .flex_row()
                    .flex_1()
                    .min_w_0()
                    .items_center()
                    .gap(7.)
                    .h(height)
                    .pl(EDGE)
                    .pr(if has_mark { RIM + CROSS + 4. } else { EDGE })
                    .rounded(self.round())
                    .bg(fill)
                    .border(1.)
                    .border_color(edge)
                    .hover_bg(hover)
                    .focus_ring(self.focus, 2., -2.)
                    .text_size(self.text_size)
                    .children(tab.icon.map(|id| icon(id).size(ICON).flex_shrink_0().text_color(self.muted)))
                    .child(label)
                    .on_key(move |ui, _, key| keys.get().key(ui, i, key))
                    .on_drag(move |ui, face, e| {
                        let ends = e.phase == DragPhase::End;
                        if drags.get().drag(ui, i, e) {
                            dragged.set_deaf(true);
                        }
                        if ends {
                            // The click of this release comes before the next frame.
                            let dragged = dragged.clone();
                            ui.after(face, Duration::ZERO, move |_, _| dragged.set_deaf(false));
                        }
                    })
                    .on_press(move |ui, _, press| {
                        match press.button {
                            PointerButton::Middle => _ = presses.get().close(ui, i),
                            PointerButton::Secondary => presses.get().act(ui, TabAct::Menu(i, press.pos)),
                            _ => return false,
                        }
                        true
                    });
                let face = choice.item(i, Role::Tab, face);
                let face = if tab.hint.is_empty() { face } else { self.tooltip(face, &tab.hint) };
                let (cross_slot, dot) = (Slot::default(), Slot::default());
                let over = || {
                    let place = div().absolute().right(RIM).top((height - CROSS) / 2.).size(CROSS);
                    place.flex_row().items_center().justify_center()
                };
                // It lies over the tab and not in it, as a screen reader hears of nothing in a tab.
                let close = (!tab.is_pinned).then(|| {
                    over()
                        .slot(&cross_slot)
                        .role(Role::Button)
                        .access_label(format!("{} {}", options.close, tab.name))
                        .rounded(if self.has_borders { 4. } else { CROSS / 2. })
                        .hover_bg(self.pressed)
                        .when(tab.is_changed, |cross| cross.opacity(0.))
                        .child(cross(self.muted).size(8.))
                        .on_click(move |ui, _| _ = closes.get().close(ui, i))
                });
                let changed = tab.is_changed.then(|| {
                    let mark = div().size(DOT).rounded(DOT / 2.).bg(self.muted);
                    over().slot(&dot).ignore_pointer().access_hidden().child(mark)
                });
                let swaps = !tab.is_pinned && tab.is_changed;
                div()
                    .slot(&boxes[i])
                    .relative()
                    .flex_row()
                    .min_w(LEAST)
                    .max_w(WIDEST)
                    .child(face)
                    .children(close)
                    .children(changed)
                    .when(swaps, |cell| {
                        cell.on_hover(move |ui, _, over| {
                            for (slot, on) in [(&cross_slot, over), (&dot, !over)] {
                                if let Some(id) = slot.get() {
                                    ui.set_opacity(id, if on { 1. } else { 0. });
                                }
                            }
                        })
                    })
            })
            .collect();
        let row = div().slot(&row).role(Role::TabList).flex_row().min_w_0().gap(GAP);
        let row = keeps_in_view(row, boxes, {
            let choice = choice.clone();
            move || choice.now()
        });
        let add = options.add.as_ref().map(|name| {
            let clear = Color::TRANSPARENT;
            let shared = shared.clone();
            self.pressable(clear, self.hover, self.pressed, clear)
                .access_label(&**name)
                .flex_shrink_0()
                .size(height)
                .child(plus(self.muted))
                .on_click(move |ui, _| shared.get().act(ui, TabAct::Add))
        });
        let row = choice.root(choice.row(row.children(cells)));
        div().local(&shared).flex_row().items_center().min_w_0().gap(GAP).child(row).children(add)
    }
}

#[cfg(test)]
mod tests {
    use organza::{Event, NodeId, PointerButton, Role, Ui, View, div, point};

    use super::{StripOptions, StripTab, TabAct};
    use crate::Theme;
    use crate::test_support::*;

    type State = (Vec<&'static str>, usize);

    /// Tabs that a view draws, of which those with a star are pinned and those with a dot have changes.
    fn tabs(names: &[&'static str], chosen: usize, width: f32, log: &Log<TabAct>) -> (Film, View<State>) {
        let log = log.clone();
        let view = View::new((names.to_vec(), chosen), move |(names, chosen): &State, view| {
            let tabs =
                names.iter().map(|name| StripTab::new(*name).pinned(name.ends_with('*')).changed(name.ends_with('.')));
            let log = log.clone();
            let act = view.on_value(move |(names, chosen): &mut State, act: TabAct| {
                log.borrow_mut().push(act);
                act.apply(names, chosen);
            });
            Theme::light().tab_strip(tabs, *chosen, &StripOptions::default(), act)
        });
        (Film::of(div().w(width).flex_col().child(view.el())), view)
    }

    /// The names of the tabs from the left, as they are drawn.
    fn names(film: &Film) -> Vec<String> {
        let tree = film.ui.access_tree().into_iter();
        tree.filter(|n| n.role == Role::Tab).map(|n| n.label).collect()
    }

    fn chosen(film: &Film) -> Vec<String> {
        let on = organza::AccessValue::Toggled(true);
        let tree = film.ui.access_tree().into_iter();
        tree.filter(|n| n.role == Role::Tab && n.value == on).map(|n| n.label).collect()
    }

    fn row(ui: &Ui) -> NodeId {
        ui.access_tree().into_iter().find(|n| n.role == Role::TabList).unwrap().id
    }

    #[test]
    fn a_press_opens_a_tab_and_its_cross_or_the_middle_button_close_it() {
        let log = Log::default();
        let (mut film, _) = tabs(&["a", "b", "c", "d"], 0, 390., &log);
        film.click_the("c");
        assert_eq!(chosen(&film), ["c"]);
        film.click_the("Close c");
        assert_eq!((names(&film).join(""), chosen(&film).join("")), ("abd".into(), "d".into()));
        let at = film.place("a").center();
        film.ui.dispatch(Event::ButtonDown { pos: at, button: PointerButton::Middle });
        film.go(0.);
        assert_eq!((names(&film).join(""), chosen(&film).join("")), ("bd".into(), "d".into()));
        film.click_the("New tab");
        assert_eq!(*log.borrow(), [TabAct::Open(2), TabAct::Close(2), TabAct::Close(0), TabAct::Add]);
    }

    #[test]
    fn a_tab_that_is_pulled_goes_between_the_others_which_make_room() {
        let log = Log::default();
        let (mut film, _) = tabs(&["a", "b", "c"], 1, 390., &log);
        let (from, to) = (film.place("a").center(), film.place("c").center());
        film.drag(from, point(to.x + 10., to.y), 0.3);
        assert_eq!(*log.borrow(), [TabAct::Move { from: 0, to: 2 }], "and its release is no press");
        film.rest();
        assert_eq!((names(&film).join(""), chosen(&film).join("")), ("bca".into(), "b".into()));
        let (from, to) = (film.place("a").center(), film.place("c").center());
        film.drag(from, point(to.x - 10., to.y), 0.3);
        assert_eq!(names(&film).join(""), "bac");
        film.rest();
        assert!(film.sleeps());
        let held = film.place("b").center();
        film.click_at(held);
        assert_eq!(log.borrow().len(), 2, "b is chosen already");
        film.click_the("a");
        assert_eq!(log.borrow().last(), Some(&TabAct::Open(1)), "a press after a pull is one again");
    }

    #[test]
    fn escape_puts_a_tab_back_that_is_in_the_hand() {
        let log = Log::default();
        let (mut film, _) = tabs(&["a", "b", "c"], 0, 390., &log);
        film.ui.focus_next();
        let (from, to) = (film.place("a").center(), film.place("c").center());
        film.ui.dispatch(Event::MouseDown { pos: from });
        film.ui.dispatch(Event::MouseMove { pos: to });
        film.go(0.1);
        assert!(film.press_key("escape"));
        film.ui.dispatch(Event::MouseUp { pos: to });
        film.rest();
        assert_eq!((names(&film).join(""), log.borrow().len()), ("abc".into(), 0));
    }

    #[test]
    fn a_pinned_tab_stays_open_and_before_the_others() {
        let log = Log::default();
        let (mut film, _) = tabs(&["a*", "b*", "c", "d"], 0, 390., &log);
        assert!(film.heard("Close a*").is_none());
        let (from, to) = (film.place("a*").center(), film.place("d").center());
        film.drag(from, to, 0.3);
        film.rest();
        assert_eq!(names(&film), ["b*", "a*", "c", "d"]);
        let (from, to) = (film.place("d").center(), film.place("b*").center());
        film.drag(from, to, 0.3);
        film.rest();
        assert_eq!(names(&film), ["b*", "a*", "d", "c"]);
        film.click_the("a*");
        assert!(film.press_key("delete") || names(&film).len() == 4);
        assert_eq!(names(&film).len(), 4);
    }

    #[test]
    fn the_keys_choose_move_and_close_and_the_focus_stays_in_the_tabs() {
        let log = Log::default();
        let (mut film, _) = tabs(&["a", "b", "c"], 0, 390., &log);
        film.ui.focus_next();
        film.go(0.);
        film.press_key("right");
        assert_eq!((film.focused(), chosen(&film).join("")), ("b".into(), "b".into()));
        let key = "shift-right".parse().unwrap();
        assert!(film.ui.key(&key));
        film.go(0.);
        assert_eq!((names(&film).join(""), film.focused()), ("acb".into(), "b".into()));
        film.press_key("delete");
        assert_eq!((names(&film).join(""), film.focused()), ("ac".into(), "c".into()));
        film.press_key("home");
        assert_eq!(film.focused(), "a");
    }

    #[test]
    fn tabs_get_narrower_and_then_scroll_and_the_chosen_one_and_the_button_are_in_view() {
        let log = Log::default();
        let long = ["A long name of a document", "Another long name", "The third one of them", "And one more of these"];
        let (mut film, view) = tabs(&long, 3, 390., &log);
        let row = row(&film.ui);
        let room = film.ui.bounds(row).unwrap();
        assert!(film.place(long[3]).right() <= room.right() + 0.01 && film.place(long[3]).w >= 80.);
        assert!(film.place("New tab").right() <= 390.01);
        view.update(&mut film.ui, |(names, chosen)| {
            names.extend(["e", "f", "g"]);
            *chosen = 6;
        });
        film.go(0.1);
        let last = film.place("g");
        assert!(last.x >= room.x && last.right() <= room.right() + 0.01, "{last:?} in {room:?}");
        assert!(film.place("New tab").right() <= 390.01);
    }

    #[test]
    fn a_tab_with_changes_says_so_and_has_a_dot_until_the_pointer_comes() {
        let (mut film, _) = tabs(&["a", "b."], 0, 390., &Log::default());
        let heard = film.heard("b.").unwrap();
        assert_eq!(heard.help, "Not saved");
        let cell = film.ui.parent(heard.id).unwrap();
        let shown = |ui: &Ui, i: usize| ui.paint(child(ui, cell, i)).unwrap().opacity;
        assert_eq!((shown(&film.ui, 1), shown(&film.ui, 2)), (0., 1.));
        let at = heard.bounds.center();
        film.point_at(at.x, at.y);
        film.go(0.);
        assert_eq!((shown(&film.ui, 1), shown(&film.ui, 2)), (1., 0.));
    }

    #[test]
    fn a_press_of_the_right_button_asks_for_a_menu_there() {
        let log = Log::default();
        let (mut film, _) = tabs(&["a", "b"], 0, 390., &log);
        let at = film.place("b").center();
        film.ui.dispatch(Event::ButtonDown { pos: at, button: PointerButton::Secondary });
        assert_eq!(*log.borrow(), [TabAct::Menu(1, at)]);
    }

    #[test]
    fn a_strip_without_tabs_and_an_act_on_none_do_nothing() {
        let (mut film, _) = tabs(&[], 0, 390., &Log::default());
        assert!(names(&film).is_empty() && film.sleeps());
        film.go(0.);
        let (mut open, mut chosen) = (vec!["a"], 0);
        for act in [TabAct::Close(1), TabAct::Open(1), TabAct::Move { from: 0, to: 1 }, TabAct::Add] {
            act.apply(&mut open, &mut chosen);
        }
        assert_eq!((open.len(), chosen), (1, 0));
        TabAct::Close(0).apply(&mut open, &mut chosen);
        assert_eq!((open.len(), chosen), (0, 0));
    }
}
