//! A dock: panels in places side by side, which the user moves by their tabs.

mod layout;

use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::time::Duration;

use organza::style::{Dimension, Display, LengthPercentageAuto};
use organza::{
    AccessValue, Color, Corners, Cursor, DragEvent, DragPhase, El, Key, KeyModifiers, Lasting, Local, Menu, MenuItem,
    NodeId, Point, PointerButton, Rect, Role, Slot, Ui, div, point, text,
};

pub use self::layout::{DockLayout, NoDockLayout};
use self::layout::{Edge, LINE, Place, Side, Target, neighbour};
use crate::callback::Callback;
use crate::outline::move_focus;
use crate::scroll_area::{along, show_in};
use crate::shortcut::cross;
use crate::theme::DISABLED;
use crate::value::{Given, Show};
use crate::{Theme, Value};

/// The height of the tabs of a place, and the most width of a tab.
const BAR: f32 = 34.;
const WIDEST: f32 = 220.;
/// The side of the box of the cross on a tab, and the space at both sides of it.
const CROSS: f32 = 18.;
/// The space between two cards and around the tabs in one, in a theme without borders.
const APART: f32 = 10.;
const AROUND: f32 = 4.;
const BESIDE: f32 = 6.;
/// The line that marks the tab of the panel that shows.
const MARK: f32 = 2.;
/// The width of the zone of a line that takes the pointer.
const GRIP: f32 = 9.;
/// The least length that the user gives a place by a line, and how far an arrow key moves it.
const LEAST: f32 = 60.;
const STEP: f32 = 16.;
/// How far the pointer goes before a press on a tab moves it.
const SLACK: f32 = 5.;
/// How near a side of a place, as a share of it, a panel gets a place of its own there.
const NEAR: f32 = 0.25;
/// How near a side of the dock, in logical pixels, it gets one along all of that. It is less over the tabs, where it
/// would be in the way of the first one.
const RIM: f32 = 12.;
const RIM_OF_TABS: f32 = 3.;
/// The width of the line between two tabs where one would come.
const GAP: f32 = 3.;

/// A panel of a [`Theme::dock`].
pub struct DockPanel {
    id: String,
    title: String,
    is_closable: bool,
    content: El,
}

impl DockPanel {
    /// A panel with `title` on its tab and `content` under that. `id` names it
    /// in a [`DockLayout`]: keep it when the title changes, as in another
    /// language. It is not empty, and no two panels have the same.
    pub fn new(id: impl Into<String>, title: impl Into<String>, content: impl Into<El>) -> DockPanel {
        DockPanel { id: id.into(), title: title.into(), is_closable: false, content: content.into() }
    }

    /// Gives the tab a cross that closes the panel. [`DockLayout::open`] opens it again.
    pub fn closable(mut self) -> DockPanel {
        self.is_closable = true;
        self
    }
}

/// The words of a [`Theme::dock`], for an app in another language.
#[derive(Clone, Debug, PartialEq)]
pub struct DockOptions {
    /// The items in the menu of a tab that move its panel: to the left, to the right, up and down.
    pub moves: [String; 4],
    /// The item that closes the panel.
    pub close: String,
}

impl Default for DockOptions {
    fn default() -> DockOptions {
        let moves = ["Move left", "Move right", "Move up", "Move down"].map(String::from);
        DockOptions { moves, close: "Close".to_string() }
    }
}

/// What the dock knows of a panel.
struct Panel {
    id: String,
    title: String,
    is_closable: bool,
    body: Slot,
}

/// The nodes of a tab.
struct Tab {
    id: String,
    node: Slot,
    label: Slot,
    mark: Slot,
}

/// The tabs and the lines as they are on the page.
#[derive(Default)]
struct Built {
    /// The layout that they were made for, without its shares.
    shape: Option<DockLayout>,
    bars: Vec<(NodeId, Vec<Tab>)>,
    grips: Vec<NodeId>,
}

/// A tab that the pointer holds.
struct Held {
    id: String,
    from: Point,
    /// Whether it went far enough to be more than a press.
    moves: bool,
    to: Option<Target>,
}

/// A line that the pointer holds: where it was taken, the share of the part before it then, and the layout.
struct Pulled {
    from: f32,
    share: f32,
    layout: DockLayout,
    /// Whether it has moved since.
    moves: bool,
}

struct State {
    me: Weak<State>,
    theme: Given<Theme>,
    options: Given<DockOptions>,
    panels: Given<Vec<Panel>>,
    layout: Value<DockLayout>,
    /// The box of the tabs, which is as large as the dock.
    bars: Slot,
    /// The box of the lines, which are over the panels.
    lines: Slot,
    /// Where a panel would come.
    hint: Slot,
    built: RefCell<Built>,
    /// The size and the layout that the tabs which show were last scrolled into view for.
    revealed: RefCell<Option<(f32, f32, DockLayout)>>,
    held: RefCell<Option<Held>>,
    pulled: RefCell<Option<Pulled>>,
    on_change: Callback<DockLayout>,
}

/// Puts an absolute node at `r`.
fn put(ui: &mut Ui, node: NodeId, r: Rect) {
    ui.set_style(node, |s| {
        (s.inset.left, s.inset.top) = (LengthPercentageAuto::Length(r.x), LengthPercentageAuto::Length(r.y));
        (s.size.width, s.size.height) = (Dimension::Length(r.w), Dimension::Length(r.h));
        s.display = Display::Flex;
    });
}

/// Takes a node that [`put`] has placed out of the dock.
fn put_away(ui: &mut Ui, node: NodeId) {
    ui.set_style(node, |s| {
        (s.inset.left, s.inset.top) = (LengthPercentageAuto::Auto, LengthPercentageAuto::Auto);
        (s.size.width, s.size.height) = (Dimension::Auto, Dimension::Auto);
        s.display = Display::None;
    });
}

impl State {
    /// The layout of the panels that there are.
    fn layout(&self) -> DockLayout {
        let panels = self.panels.get();
        self.layout.get().cleaned(|id| panels.iter().any(|panel| panel.id == id))
    }

    /// The dock in the window. None before it is laid out.
    fn bounds(&self, ui: &Ui) -> Option<Rect> {
        ui.bounds(self.bars.get()?).filter(|r| r.w > 0. && r.h > 0.)
    }

    /// The height of the tabs of a place.
    fn bar(&self) -> f32 {
        self.theme.get().row_height(BAR)
    }

    /// The space between two places, with a line in it, or the page where the places are cards.
    fn gap(&self) -> f32 {
        if self.theme.get().has_borders { LINE } else { APART }
    }

    fn arrange(&self, ui: &Ui, layout: &DockLayout) -> (Vec<Place>, Vec<Edge>) {
        let room = self.bounds(ui).map_or(Rect::new(0., 0., 0., 0.), |r| Rect::new(0., 0., r.w, r.h));
        layout.arrange(room, self.bar(), self.gap())
    }

    /// Draws the layout: makes the tabs and the lines again when there are others, and puts all in its place.
    fn refresh(&self, ui: &mut Ui) {
        let Some(whole) = self.bounds(ui) else { return };
        let (layout, theme) = (self.layout(), self.theme.get());
        let (places, edges) = self.arrange(ui, &layout);
        let shape = Some(layout.shape());
        let mut scrolled = Vec::new();
        if self.built.borrow().shape != shape {
            scrolled = self.build(ui, &places, &edges);
            self.built.borrow_mut().shape = shape;
        }
        // What shows is raised to the panel, or a pill where the tabs lie on the same card as that.
        let (on, mark_ink) = match theme.has_borders {
            true => (theme.surface, theme.accent),
            false => (theme.pressed, Color::TRANSPARENT),
        };
        let built = self.built.borrow();
        let mut shows = vec![false; self.panels.get().len()];
        for (place, (bar, tabs)) in places.iter().zip(&built.bars) {
            put(ui, *bar, place.bar);
            for (index, tab) in tabs.iter().enumerate() {
                let is_shown = index == place.shown;
                if let (Some(node), Some(label), Some(mark)) = (tab.node.get(), tab.label.get(), tab.mark.get()) {
                    ui.set_bg(node, if is_shown { on } else { Color::TRANSPARENT });
                    ui.set_hover(node, |look| look.bg = Some(if is_shown { on } else { theme.hover }));
                    ui.set_tab_index(node, if is_shown { 0 } else { -1 });
                    ui.set_access(node, |a| a.value = AccessValue::Toggled(is_shown));
                    ui.set_text_color(label, if is_shown { theme.text } else { theme.muted });
                    ui.set_bg(mark, if is_shown { mark_ink } else { Color::TRANSPARENT });
                }
                let panel = self.panels.get().iter().position(|panel| panel.id == tab.id).filter(|_| is_shown);
                if let Some((panel, body)) = panel.and_then(|at| Some((at, self.panels.get()[at].body.get()?))) {
                    put(ui, body, place.body);
                    shows[panel] = true;
                }
            }
        }
        for (panel, _) in self.panels.get().iter().zip(shows).filter(|(_, shows)| !shows) {
            if let Some(body) = panel.body.get() {
                put_away(ui, body);
            }
        }
        for (edge, &grip) in edges.iter().zip(&built.grips) {
            let (r, wide) = (edge.line, GRIP.max(self.gap()));
            let more = (wide - self.gap()) / 2.;
            let r =
                if edge.is_row { Rect::new(r.x - more, r.y, wide, r.h) } else { Rect::new(r.x, r.y - more, r.w, wide) };
            put(ui, grip, r);
            let now = (edge.shares[0] / (edge.shares[0] + edge.shares[1]) * 100.).round();
            ui.set_access(grip, |a| a.value = AccessValue::Number { now, min: 0., max: 100. });
        }
        drop(built);
        if !scrolled.is_empty() {
            ui.layout();
            scrolled.into_iter().for_each(|(bar, x)| ui.scroll_to_x(bar, x));
        }
        // Else the user may have scrolled to others.
        let now = Some((whole.w, whole.h, layout));
        if self.revealed.replace(now.clone()) != now {
            self.reveal(ui, &places);
        }
    }

    /// Scrolls the tabs of each place as little as shows the one of its panel.
    fn reveal(&self, ui: &mut Ui, places: &[Place]) {
        ui.layout();
        let built = self.built.borrow();
        let shown = built.bars.iter().zip(places).filter_map(|((bar, tabs), place)| {
            Some((*bar, ui.bounds(*bar)?, ui.bounds(tabs.get(place.shown)?.node.get()?)?))
        });
        let shown: Vec<(NodeId, Rect, Rect)> = shown.collect();
        drop(built);
        for (bar, room, tab) in shown {
            show_in(ui, bar, room, tab);
        }
    }

    /// Makes the tabs and the lines. Returns how far the tabs of each place were scrolled.
    fn build(&self, ui: &mut Ui, places: &[Place], edges: &[Edge]) -> Vec<(NodeId, f32)> {
        let (Some(bars), Some(lines)) = (self.bars.get(), self.lines.get()) else { return Vec::new() };
        let focused = self.focused(ui);
        // A drag hears of no end when its node goes.
        if self.held.take().is_some() {
            self.show_hint(ui, None);
        }
        if self.pulled.take().is_some_and(|pulled| pulled.moves) {
            let me = self.me.clone();
            // The app may be in the middle of a change.
            ui.after(bars, Duration::ZERO, move |ui, _| {
                if let Some(state) = me.upgrade() {
                    state.layout.tell(ui, &state.on_change, state.layout.get());
                }
            });
        }
        let before = self.built.take().bars.into_iter().filter_map(|(bar, tabs)| Some((ui.scroll_x(bar)?, tabs)));
        let before: Vec<(f32, Vec<Tab>)> = before.collect();
        let mut scrolled = Vec::new();
        ui.clear_children(bars);
        ui.clear_children(lines);
        let mut built = Built::default();
        for place in places {
            let (tabs, els): (Vec<Tab>, Vec<El>) = place.panels.iter().map(|id| self.tab(id)).unzip();
            let bar = div().role(Role::TabList).absolute().flex_row().overflow_x_scroll().on_wheel(along);
            let theme = self.theme.get();
            let round = theme.frame_radius();
            let bar = match theme.has_borders {
                true => bar.bg(theme.background),
                false => bar.bg(theme.surface).rounded_corners(Corners { tl: round, tr: round, bl: 0., br: 0. }),
            };
            let bar = bar.when(!theme.has_borders, |bar| bar.p(AROUND).gap(2.));
            let Some(bar) = ui.append(bars, bar.children(els)) else { continue };
            let was = before.iter().find(|(_, before)| before.iter().any(|tab| place.panels.contains(&tab.id)));
            scrolled.extend(was.map(|&(x, _)| (bar, x)).filter(|&(_, x)| x > 0.));
            built.bars.push((bar, tabs));
        }
        for (index, edge) in edges.iter().enumerate() {
            built.grips.extend(ui.append(lines, self.grip(index, edge.is_row)));
        }
        self.built.replace(built);
        if let Some(id) = focused {
            self.focus(ui, &id);
        }
        scrolled
    }

    fn tab(&self, id: &str) -> (Tab, El) {
        let theme = self.theme.get();
        let panels = self.panels.get();
        let panel = panels.iter().find(|panel| panel.id == id);
        let (title, is_closable) = panel.map_or(("", false), |panel| (&panel.title, panel.is_closable));
        let tab = Tab { id: id.to_string(), node: Slot::default(), label: Slot::default(), mark: Slot::default() };
        // What it does with its own id.
        let with = |f: fn(&State, &mut Ui, &str)| {
            let (me, id) = (self.me.clone(), id.to_string());
            move |ui: &mut Ui, _: NodeId| {
                if let Some(state) = me.upgrade() {
                    f(&state, ui, &id);
                }
            }
        };
        let (drags, presses, keys) = (self.me.clone(), self.me.clone(), self.me.clone());
        let (dragged, pressed, keyed) = (id.to_string(), id.to_string(), id.to_string());
        let label = text(title).slot(&tab.label).truncate().min_w_0().text_size(theme.text_size);
        let mark = div().slot(&tab.mark).absolute().left(0.).right(0.).top(0.).h(MARK);
        let el = div()
            .slot(&tab.node)
            .role(Role::Tab)
            .access_label(title)
            .relative()
            .focusable()
            .cursor(Cursor::Pointer)
            .flex_row()
            .items_center()
            .flex_shrink_0()
            .max_w(WIDEST)
            .when(!theme.has_borders, |tab| tab.rounded(theme.round()))
            .pl(12.)
            .pr(if is_closable { 2. * BESIDE + CROSS } else { 12. })
            .focus_ring(theme.focus, 2., -2.)
            .child(label)
            .child(mark)
            .on_click(with(State::show_panel))
            .on_drag(move |ui, _, e| {
                if let Some(state) = drags.upgrade() {
                    state.drag(ui, &dragged, e);
                }
            })
            .on_press(move |ui, _, press| {
                let is_menu = press.button == PointerButton::Secondary;
                if let Some(state) = presses.upgrade().filter(|_| is_menu) {
                    state.open_menu(ui, &pressed, press.pos);
                }
                is_menu
            })
            .on_key(move |ui, _, key| keys.upgrade().is_some_and(|state| state.key(ui, &keyed, key)));
        if !is_closable {
            return (tab, el);
        }
        // It lies over the tab and not in it, as a screen reader hears of nothing in a tab.
        let close = div()
            .role(Role::Button)
            .access_label(&*self.options.get().close)
            .absolute()
            .right(BESIDE)
            .top((self.bar() - CROSS) / 2. - if theme.has_borders { 0. } else { AROUND })
            .flex_row()
            .items_center()
            .justify_center()
            .size(CROSS)
            .rounded(4.)
            .hover_bg(theme.pressed)
            .child(cross(theme.muted))
            .on_click(with(|state, ui, id| {
                state.focus(ui, id);
                state.close(ui, id);
            }));
        (tab, div().relative().flex_row().flex_shrink_0().child(el).child(close))
    }

    /// The line `index` between two parts.
    fn grip(&self, index: usize, is_row: bool) -> El {
        let theme = self.theme.get();
        let line = Slot::default();
        let along = move |p: Point| if is_row { p.x } else { p.y };
        let looks = [theme.edge(), theme.muted];
        let (drags, keys, presses, hovered) = (self.me.clone(), self.me.clone(), self.me.clone(), line.clone());
        let more = (GRIP.max(self.gap()) - LINE) / 2.;
        let line = div().slot(&line).absolute().bg(looks[0]);
        let line =
            if is_row { line.left(more).w(LINE).top(0.).bottom(0.) } else { line.top(more).h(LINE).left(0.).right(0.) };
        div()
            .role(Role::Slider)
            .absolute()
            .focusable()
            .focus_ring(theme.focus, 2., -3.)
            .cursor(if is_row { Cursor::ResizeX } else { Cursor::ResizeY })
            .child(line)
            .on_hover(move |ui, _, over| {
                if let Some(line) = hovered.get() {
                    ui.set_bg(line, looks[usize::from(over)]);
                }
            })
            .on_drag(move |ui, _, e| {
                if let Some(state) = drags.upgrade() {
                    state.pull(ui, index, e.phase, along(e.pos));
                }
            })
            .on_press(move |ui, _, press| {
                if let Some(state) = presses.upgrade().filter(|_| press.count == 2) {
                    state.set_share(ui, index, |edge| (edge.shares[0] + edge.shares[1]) / 2.);
                    // A hand that is not quite still would move the line from where it was before.
                    state.pulled.take();
                }
                false
            })
            .on_key(move |ui, _, key| keys.upgrade().is_some_and(|state| state.line_key(ui, index, key)))
    }

    /// The id of the panel whose tab has the focus.
    fn focused(&self, ui: &Ui) -> Option<String> {
        let focused = ui.focused()?;
        let built = self.built.borrow();
        let mut tabs = built.bars.iter().flat_map(|(_, tabs)| tabs);
        tabs.find(|tab| tab.node.get() == Some(focused)).map(|tab| tab.id.clone())
    }

    /// The node of the tab of the panel `id`.
    fn tab_of(&self, id: &str) -> Option<NodeId> {
        self.built.borrow().bars.iter().flat_map(|(_, tabs)| tabs).find(|tab| tab.id == id)?.node.get()
    }

    fn focus(&self, ui: &mut Ui, id: &str) {
        if let Some(tab) = self.tab_of(id) {
            move_focus(ui, tab);
        }
    }

    /// Changes the layout for the user.
    fn change(&self, ui: &mut Ui, layout: DockLayout) {
        if self.layout.put(layout.clone()) {
            self.refresh(ui);
            self.layout.tell(ui, &self.on_change, layout);
        }
    }

    fn show_panel(&self, ui: &mut Ui, id: &str) {
        let mut layout = self.layout();
        layout.open(id);
        self.change(ui, layout);
    }

    /// Closes the panel `id`. When its tab had the focus, the one that shows in its place gets it.
    fn close(&self, ui: &mut Ui, id: &str) {
        let had_focus = self.focused(ui).is_some_and(|focused| focused == id);
        let mut layout = self.layout();
        let (places, _) = self.arrange(ui, &layout);
        let at = places.iter().position(|place| place.panels.iter().any(|panel| panel == id)).unwrap_or(0);
        layout.close(id);
        self.change(ui, layout);
        let (places, _) = self.arrange(ui, &self.layout());
        if let Some(place) = places.get(at).or(places.last()).filter(|_| had_focus) {
            self.focus(ui, &place.panels[place.shown]);
        }
    }

    /// Where the panel `id` goes to `side`: out of a place that it shares, and else into the next one.
    fn beside(&self, ui: &Ui, id: &str, side: Side) -> Option<Target> {
        let (places, _) = self.arrange(ui, &self.layout());
        let at = places.iter().position(|place| place.panels.iter().any(|panel| panel == id))?;
        if places[at].panels.len() > 1 {
            return Some(Target::Side(places[at].path.clone(), side));
        }
        let next = &places[neighbour(&places, at, side, self.gap())?];
        Some(Target::Tab(next.path.clone(), next.panels.len()))
    }

    /// Moves the panel `id` to `side` by a key or by the menu. Returns whether there was a place for it.
    fn shift(&self, ui: &mut Ui, id: &str, side: Side) -> bool {
        let Some(to) = self.beside(ui, id, side) else { return false };
        self.change(ui, self.layout().moved(id, &to));
        self.focus(ui, id);
        true
    }

    fn open_menu(&self, ui: &mut Ui, id: &str, at: Point) {
        let mut menu = Menu::default();
        for (side, words) in Side::ALL.into_iter().zip(&self.options.get().moves) {
            let (me, there, moved, asked) = (self.me.clone(), self.me.clone(), id.to_string(), id.to_string());
            let item = MenuItem::new(words, move |ui| {
                if let Some(state) = me.upgrade() {
                    state.shift(ui, &moved, side);
                }
            });
            menu =
                menu.item(item.enabled_when(move |ui| {
                    there.upgrade().is_some_and(|state| state.beside(ui, &asked, side).is_some())
                }));
        }
        if self.is_closable(id) {
            let (me, id) = (self.me.clone(), id.to_string());
            menu = menu.separator().item(MenuItem::new(&self.options.get().close, move |ui| {
                if let Some(state) = me.upgrade() {
                    state.close(ui, &id);
                }
            }));
        }
        self.theme.get().open_menu(ui, at, menu);
    }

    fn is_closable(&self, id: &str) -> bool {
        self.panels.get().iter().any(|panel| panel.id == id && panel.is_closable)
    }

    fn key(&self, ui: &mut Ui, id: &str, key: &Key) -> bool {
        if key.name == "escape" {
            // The panel stays where it is.
            let was = self.held.take().is_some_and(|held| held.moves);
            self.show_hint(ui, None);
            return was;
        }
        let sides = ["left", "right", "up", "down"].iter().position(|&name| name == key.name);
        if key.modifiers() == (KeyModifiers { shift: true, ..Default::default() }) {
            return sides.is_some_and(|side| self.shift(ui, id, Side::ALL[side]));
        }
        if key.modifiers() != Default::default() {
            return false;
        }
        // The key that a Mac calls Delete is Backspace.
        if matches!(key.name.as_str(), "delete" | "backspace") {
            let closes = self.is_closable(id);
            if closes {
                self.close(ui, id);
            }
            return closes;
        }
        let (places, _) = self.arrange(ui, &self.layout());
        let Some(place) = places.iter().find(|place| place.panels.iter().any(|panel| panel == id)) else {
            return false;
        };
        let (count, at) = (place.panels.len(), place.shown);
        let to = match key.name.as_str() {
            "right" => (at + 1) % count,
            "left" => (at + count - 1) % count,
            "home" => 0,
            "end" => count - 1,
            _ => return false,
        };
        self.show_panel(ui, &place.panels[to]);
        self.focus(ui, &place.panels[to]);
        true
    }

    /// Goes on with a drag of the tab of the panel `id`.
    fn drag(&self, ui: &mut Ui, id: &str, e: DragEvent) {
        match e.phase {
            DragPhase::Start => {
                self.held.replace(Some(Held { id: id.to_string(), from: e.pos, moves: false, to: None }));
            }
            DragPhase::Move => {
                // Escape has let it go.
                let Some(mut held) = self.held.take() else { return };
                held.moves |= (e.pos.x - held.from.x).hypot(e.pos.y - held.from.y) >= SLACK;
                if held.moves {
                    let found = self.target(ui, id, e.pos);
                    self.show_hint(ui, found.as_ref().map(|(_, hint)| *hint));
                    held.to = found.map(|(to, _)| to);
                }
                self.held.replace(Some(held));
            }
            DragPhase::End => {
                self.show_hint(ui, None);
                if let Some(Held { id, to: Some(to), .. }) = self.held.take() {
                    self.change(ui, self.layout().moved(&id, &to));
                }
            }
        }
    }

    /// Where the panel `id` goes when it is let go at `pos`, with the part of the dock that it gets. None where it
    /// stays as it is.
    fn target(&self, ui: &Ui, id: &str, pos: Point) -> Option<(Target, Rect)> {
        let whole = self.bounds(ui)?;
        let p = point(pos.x - whole.x, pos.y - whole.y);
        let whole = Rect::new(0., 0., whole.w, whole.h);
        let layout = self.layout();
        let (places, _) = self.arrange(ui, &layout);
        let found = self.aim(ui, whole, &places, p)?;
        // Dropped there, nothing would change.
        (layout.moved(id, &found.0).shape() != layout.shape()).then_some(found)
    }

    fn aim(&self, ui: &Ui, whole: Rect, places: &[Place], p: Point) -> Option<(Target, Rect)> {
        /// How far `p` is from each side of `r`.
        fn far(r: Rect, p: Point) -> [f32; 4] {
            [p.x - r.x, r.right() - p.x, p.y - r.y, r.bottom() - p.y]
        }
        let nearest = |far: [f32; 4]| {
            let sides = Side::ALL.into_iter().zip(far);
            sides.min_by(|a, b| a.1.total_cmp(&b.1)).unwrap_or((Side::Left, f32::MAX))
        };
        if !whole.contains(p) {
            return None;
        }
        let at_side = |path: Vec<usize>, side: Side, r: Rect| {
            let to = Target::Side(path, side);
            let hint = side.of(r, to.share());
            (to, hint)
        };
        let is_at_tabs = places.iter().any(|place| place.bar.contains(p));
        let (side, off) = nearest(far(whole, p));
        if off < if is_at_tabs { RIM_OF_TABS } else { RIM } && places.len() > 1 {
            return Some(at_side(Vec::new(), side, whole));
        }
        // On a line between two places it is in none.
        let at = places.iter().position(|place| place.whole().contains(p))?;
        let place = &places[at];
        if is_at_tabs {
            return Some(self.aim_at_tab(ui, whole, at, place, p));
        }
        let [left, right, up, down] = far(place.body, p);
        let shares = [left / place.body.w, right / place.body.w, up / place.body.h, down / place.body.h];
        let (side, off) = nearest(shares);
        if off < NEAR {
            return Some(at_side(place.path.clone(), side, place.whole()));
        }
        Some((Target::Tab(place.path.clone(), place.panels.len()), place.whole()))
    }

    /// The gap between two tabs that is the nearest to `p`.
    fn aim_at_tab(&self, ui: &Ui, whole: Rect, at: usize, place: &Place, p: Point) -> (Target, Rect) {
        let built = self.built.borrow();
        let origin = self.bounds(ui).unwrap_or(whole);
        let tabs = built.bars.get(at).into_iter().flat_map(|(_, tabs)| tabs);
        let tabs: Vec<Rect> =
            tabs.filter_map(|tab| ui.bounds(tab.node.get()?)).map(|r| r.offset(-origin.x, -origin.y)).collect();
        let index = tabs.iter().filter(|r| r.center().x < p.x).count();
        let x = tabs.get(index).map(|r| r.x).or(tabs.last().map(Rect::right)).unwrap_or(place.bar.x);
        let x = (x - GAP / 2.).max(place.bar.x);
        (Target::Tab(place.path.clone(), index), Rect::new(x, place.bar.y, GAP, place.bar.h))
    }

    /// Shows where the panel that is dragged would come.
    fn show_hint(&self, ui: &mut Ui, r: Option<Rect>) {
        let Some(hint) = self.hint.get() else { return };
        match r {
            Some(r) => put(ui, hint, r),
            None => put_away(ui, hint),
        }
    }

    /// Gives the part before the line `index` the share that `of` says, and the part after it the rest of theirs.
    /// Returns the layout when that is another one.
    fn share(&self, ui: &mut Ui, index: usize, of: impl FnOnce(&Edge) -> f32) -> Option<DockLayout> {
        let mut layout = self.layout();
        let (_, edges) = self.arrange(ui, &layout);
        let edge = edges.get(index).filter(|edge| edge.room > 0.)?;
        let both = edge.shares[0] + edge.shares[1];
        let least = (LEAST / edge.room).min(both / 2.);
        let first = of(edge).clamp(least, both - least);
        layout.share_out(&edge.path, edge.index, [first, both - first]);
        let other = self.layout.put(layout.clone());
        if other {
            self.refresh(ui);
        }
        other.then_some(layout)
    }

    fn set_share(&self, ui: &mut Ui, index: usize, of: impl FnOnce(&Edge) -> f32) {
        if let Some(layout) = self.share(ui, index, of) {
            self.layout.tell(ui, &self.on_change, layout);
        }
    }

    /// Goes on with a drag of the line `index`. The app hears of it at its end.
    fn pull(&self, ui: &mut Ui, index: usize, phase: DragPhase, at: f32) {
        match phase {
            DragPhase::Start => {
                let layout = self.layout();
                let share = self.arrange(ui, &layout).1.get(index).map_or(0., |edge| edge.shares[0]);
                self.pulled.replace(Some(Pulled { from: at, share, layout, moves: false }));
            }
            DragPhase::Move => {
                let Some((from, share)) = self.pulled.borrow().as_ref().map(|pulled| (pulled.from, pulled.share))
                else {
                    return;
                };
                let moves = self.share(ui, index, |edge| share + (at - from) / edge.room).is_some();
                if let Some(pulled) = &mut *self.pulled.borrow_mut() {
                    pulled.moves |= moves;
                }
            }
            DragPhase::End => {
                let layout = self.layout();
                if self.pulled.take().is_some_and(|pulled| pulled.layout != layout) {
                    self.layout.tell(ui, &self.on_change, layout);
                }
            }
        }
    }

    fn line_key(&self, ui: &mut Ui, index: usize, key: &Key) -> bool {
        if key.modifiers() != Default::default() {
            return false;
        }
        let by = match key.name.as_str() {
            "right" | "down" => STEP,
            "left" | "up" => -STEP,
            "home" => f32::MIN,
            "end" => f32::MAX,
            _ => return false,
        };
        self.set_share(ui, index, |edge| edge.shares[0] + by / edge.room);
        true
    }
}

impl Lasting for State {
    fn fits(&self, next: &Self) -> bool {
        self.layout.fits(&next.layout)
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        self.on_change.go_on(&next.on_change);
        let named = |panels: &[Panel]| -> Vec<(String, String, bool)> {
            panels.iter().map(|panel| (panel.id.clone(), panel.title.clone(), panel.is_closable)).collect()
        };
        let others = named(&self.panels.get()) != named(&next.panels.get());
        self.panels.take(&next.panels);
        if self.theme.go_on(&next.theme) | self.options.go_on(&next.options) | others {
            self.built.borrow_mut().shape = None;
        }
        self.layout.go_on(ui, self, &next.layout, false);
        self.refresh(ui);
    }
}

impl Show<DockLayout> for State {
    fn show(&self, ui: &mut Ui, _: DockLayout) {
        self.refresh(ui);
    }
}

impl Theme {
    /// Panels in places side by side, as in an editor, which the user moves. A
    /// drag of a tab puts its panel between other tabs, among those of another
    /// place, or into a place of its own at a side of one or of the whole dock,
    /// and the part that it gets is shown on the way; Escape leaves it where it
    /// was. A drag of the line between two places gives them other sizes, and a
    /// double press the same one. Tab stops at the tab that shows in each place:
    /// Left, Right, Home and End show another one there, Delete closes its panel
    /// when that can be closed, and Shift with an arrow key moves the panel, as
    /// the menu does that a press with the second button opens. A panel keeps
    /// its state wherever it goes.
    ///
    /// `layout` says where the panels are at first, and `on_change` is called
    /// with the new layout after each change, for the app to save it. A panel
    /// that is not in it is closed. Give it a [`Value`] to read and set the
    /// layout from outside, such as for a menu that opens panels. The app sets
    /// the size of the returned element, and a panel fills its place with `flex_1`.
    ///
    /// ```
    /// use organza::div;
    /// use organza_widgets::{DockLayout, DockOptions, DockPanel, Theme};
    ///
    /// let theme = Theme::light();
    /// let panels = [
    ///     DockPanel::new("files", "Files", div().flex_1()),
    ///     DockPanel::new("code", "Code", div().flex_1()),
    ///     DockPanel::new("terminal", "Terminal", div().flex_1()).closable(),
    /// ];
    /// let first = DockLayout::row([(0.25, DockLayout::tabs(["files"])), (0.75, DockLayout::tabs(["code", "terminal"]))]);
    /// let dock = theme.dock(panels, first, &DockOptions::default(), |_, layout| println!("{layout}")).size_full();
    /// # let _ = dock;
    /// ```
    pub fn dock(
        &self,
        panels: impl IntoIterator<Item = DockPanel>,
        layout: impl Into<Value<DockLayout>>,
        options: &DockOptions,
        on_change: impl FnMut(&mut Ui, DockLayout) + 'static,
    ) -> El {
        let mut known = Vec::new();
        let mut bodies = Vec::new();
        for DockPanel { id, title, is_closable, content } in panels {
            let body = Slot::default();
            let el = div()
                .key(&id)
                .slot(&body)
                .role(Role::Group)
                .access_label(&*title)
                .absolute()
                .flex_col()
                .overflow_hidden()
                .bg(self.surface)
                .rounded_corners(if self.has_borders {
                    Corners::all(0.)
                } else {
                    Corners { tl: 0., tr: 0., bl: self.frame_radius(), br: self.frame_radius() }
                })
                .hidden()
                .child(content);
            bodies.push(el);
            known.push(Panel { id, title, is_closable, body });
        }
        let state = Rc::new_cyclic(|me| State {
            me: me.clone(),
            theme: Given::new(self.clone()),
            options: Given::new(options.clone()),
            panels: Given::new(known),
            layout: layout.into(),
            bars: Slot::default(),
            lines: Slot::default(),
            hint: Slot::default(),
            built: RefCell::default(),
            revealed: RefCell::default(),
            held: RefCell::default(),
            pulled: RefCell::default(),
            on_change: Callback::new(on_change),
        });
        state.layout.shown_by(&state);
        let shared = Local::of(&state);
        let fitted = shared.clone();
        // It scrolls nowhere: the metrics tell of the size of the dock.
        let bars = div().slot(&state.bars).absolute().left(0.).right(0.).top(0.).bottom(0.).overflow_y_scroll();
        let bars = bars.keep_children().on_scroll_metrics(move |ui, _, _| fitted.get().refresh(ui));
        let lines = div().slot(&state.lines).absolute().left(0.).top(0.).keep_children();
        let hint = div()
            .slot(&state.hint)
            .absolute()
            .rounded(2.)
            .bg(self.focus.opacity(0.18))
            .border(1.5)
            .border_color(self.focus)
            .hidden();
        div()
            .local(&shared)
            .relative()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .bg(self.bar_fill())
            .disabled_opacity(DISABLED)
            .child(bars)
            .children(bodies)
            .child(lines)
            .child(hint)
    }
}

#[cfg(test)]
mod tests;
