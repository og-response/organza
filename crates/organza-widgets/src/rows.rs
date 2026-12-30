//! Rows of one height of which only those in view are nodes: what a table, a
//! tree, a combobox and the command palette share.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use organza::style::{Dimension, Display, LengthPercentageAuto};
use organza::{
    Color, El, GridShape, IconId, Key, KeyModifiers, NodeId, Point, PressEvent, Role, Slot, Ui, VirtualGrid, div,
};

use crate::Theme;
use crate::chosen::Ranges;
use crate::value::Given;

/// How often carried rows look where the pointer is.
const FOLLOW: Duration = Duration::from_millis(16);
/// How near to the top or the bottom of the view carried rows make it scroll, and how far each time at most.
const EDGE: f32 = 28.;
const FASTEST: f32 = 14.;
/// How thick the line is that shows where carried rows go.
const LINE: f32 = 2.;
/// The side of an icon in a row, and the space after it.
const ICON: f32 = 16.;
const ICON_GAP: f32 = 6.;

/// A widget that shows rows. Its nodes keep it alive.
pub(crate) trait Listed: 'static {
    /// The parts of a row that change from item to item.
    type Parts: 'static;
    fn rows(&self) -> &Rows<Self::Parts>;
    /// The box that holds the rows, with what the widget adds to it.
    fn body(&self, body: El) -> El {
        body
    }
    /// A row with nothing in it yet.
    fn make(&self) -> (El, Self::Parts);
    /// Shows the item `index` in a row.
    fn fill(&self, ui: &mut Ui, parts: &Self::Parts, index: usize);
    /// The row `index` was pressed.
    fn press(self: &Rc<Self>, ui: &mut Ui, index: usize, press: PressEvent);
    /// The user chose other rows at the end of a press.
    fn picked(&self, ui: &mut Ui, picked: Picked) {
        let _ = (ui, picked);
    }
    /// Whether the user can carry the chosen rows to another place.
    fn moves(&self) -> bool {
        false
    }
    /// Where the chosen rows would go from `spot`, when that is another place than theirs.
    fn goal(&self, spot: Spot) -> Option<Goal> {
        let _ = spot;
        None
    }
    /// The chosen rows were let go at `spot`.
    fn moved(self: &Rc<Self>, ui: &mut Ui, spot: Spot) {
        let _ = (ui, spot);
    }
}

/// A point among the rows: how far from their left, and how many rows down. 1.5 is the middle of the second row.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Spot {
    pub x: f32,
    pub row: f32,
}

/// What shows where carried rows would go.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Goal {
    /// A line above the row `before`, or below the last one, that starts `left` from the left of the rows.
    Line { before: usize, left: f32 },
    /// A frame around the row.
    Frame(usize),
}

/// What a press or a key changed.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Picked {
    /// The row that is the selected one from now on, when it was another one before.
    pub to: Option<usize>,
    /// Whether other rows are chosen now.
    pub rows: bool,
}

/// How a row that the user goes to is chosen.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum How {
    /// It alone.
    Only,
    /// Together with the others, or not any more.
    Toggle,
    /// All from where the last press was up to it.
    Extend,
    /// The same, together with the others.
    Add,
}

/// The value that a row carries: the body of its list, so that no other list takes it.
struct Carried(Slot);

/// A row that is a node. It shows one item after another as the view scrolls.
struct Row<P> {
    index: Rc<Cell<usize>>,
    parts: P,
}

pub(crate) struct Rows<P> {
    pub view: Slot,
    body: Slot,
    grid: RefCell<Option<VirtualGrid<Row<P>>>>,
    shape: GridShape,
    count: Cell<usize>,
    /// The row that the user is at, from which the arrow keys go on.
    at: Cell<Option<usize>>,
    /// The chosen rows, which are filled. In a list for one row that is the one at `at`.
    chosen: RefCell<Ranges>,
    /// Where Shift chooses from.
    from: Cell<Option<usize>>,
    /// Whether the user can choose several rows.
    pub many: Cell<bool>,
    /// A pressed row of several chosen ones, which are chosen until the release: they may be carried away.
    pending: Cell<Option<usize>>,
    /// The line or the frame that shows where carried rows go.
    goal: Cell<Option<NodeId>>,
    look: Given<Look>,
}

struct Look {
    chosen: Color,
    hover: Color,
    radius: f32,
    goal: Color,
}

impl<P: 'static> Rows<P> {
    /// `count` rows, `height` high, with `inset` around them all.
    pub fn new(theme: &Theme, height: f32, inset: f32, count: usize, at: Option<usize>) -> Rows<P> {
        Rows {
            view: Slot::default(),
            body: Slot::default(),
            grid: RefCell::new(None),
            shape: GridShape::rows(height).padding(inset, inset, inset),
            count: Cell::new(count),
            at: Cell::new(at),
            chosen: RefCell::new(at.map_or(Ranges::default(), |at| Ranges::of(at..at + 1))),
            from: Cell::new(at),
            many: Cell::new(false),
            pending: Cell::new(None),
            goal: Cell::new(None),
            look: Given::new(Look {
                chosen: theme.pressed,
                hover: theme.hover,
                radius: if inset > 0. { theme.radius } else { 0. },
                goal: theme.focus,
            }),
        }
    }

    pub fn at(&self) -> Option<usize> {
        self.at.get()
    }

    /// The chosen row that the user is at, or else the first chosen one.
    pub fn selected(&self) -> Option<usize> {
        let chosen = self.chosen.borrow();
        self.at.get().filter(|&at| chosen.contains(at)).or_else(|| chosen.first())
    }

    pub fn chosen(&self) -> Ranges {
        self.chosen.borrow().clone()
    }

    pub fn count(&self) -> usize {
        self.count.get()
    }

    /// Calls `f` with the parts of every row that is a node.
    pub fn each(&self, mut f: impl FnMut(&P)) {
        if let Ok(grid) = self.grid.try_borrow()
            && let Some(grid) = grid.as_ref()
        {
            grid.cells().iter().for_each(|cell| f(&cell.state.parts));
        }
    }

    /// Where the arrow keys, Home, End, Page Up and Page Down go from the chosen row.
    /// None for another key, and when there are no rows.
    pub fn step(&self, key: &Key) -> Option<usize> {
        let last = self.count.get().checked_sub(1)?;
        if key.modifiers() != Default::default() {
            return None;
        }
        let page = self.grid.borrow().as_ref().map_or(1, VirtualGrid::rows_in_view);
        let at = self.at.get();
        Some(match key.name.as_str() {
            "down" => at.map_or(0, |at| (at + 1).min(last)),
            "up" => at.map_or(last, |at| at.saturating_sub(1)),
            "pagedown" => at.map_or(0, |at| (at + page).min(last)),
            "pageup" => at.map_or(last, |at| at.saturating_sub(page)),
            "home" => 0,
            "end" => last,
            _ => return None,
        })
    }

    /// Where a key goes, and how it chooses that row.
    fn go(&self, key: &Key) -> Option<(usize, How)> {
        if self.many.get() && key.modifiers() == (KeyModifiers { shift: true, ..Default::default() }) {
            return self.step(&Key { shift: false, ..key.clone() }).map(|to| (to, How::Extend));
        }
        self.step(key).map(|to| (to, How::Only))
    }

    /// How a press with `modifiers` chooses its row.
    fn how(&self, modifiers: KeyModifiers) -> How {
        match (self.many.get(), modifiers.command, modifiers.shift) {
            (false, ..) | (true, false, false) => How::Only,
            (true, true, false) => How::Toggle,
            (true, false, true) => How::Extend,
            (true, true, true) => How::Add,
        }
    }

    /// The place of the window point `p` among the rows.
    fn spot(&self, ui: &Ui, p: Point) -> Option<Spot> {
        let view = ui.drawn_bounds(self.view.get()?)?;
        let (down, across) = (ui.scroll_y(self.view.get()?)?, ui.scroll_x(self.view.get()?).unwrap_or(0.));
        let GridShape { height, top, side, .. } = self.shape;
        Some(Spot { x: p.x - view.x + across - side, row: (p.y - view.y + down - top) / height })
    }

    /// Fills `row` or not, by whether it is a chosen one.
    fn mark(&self, ui: &mut Ui, row: NodeId, on: bool) {
        let Look { chosen, hover, .. } = *self.look.get();
        let (bg, over) = if on { (chosen, chosen) } else { (Color::TRANSPARENT, hover) };
        ui.set_bg(row, bg);
        ui.set_hover(row, |r| r.bg = Some(over));
        ui.set_access(row, |a| a.selected = on);
    }
}

/// Lets the rows of `list` be carried to another place in its `view`.
pub(crate) fn movable<L: Listed>(list: impl Fn() -> Rc<L> + 'static, view: El) -> El {
    let list = Rc::new(list);
    let over = list.clone();
    view.on_drop_over(move |ui, _, entered| {
        let list = over();
        let rows = list.rows();
        if let Some(goal) = rows.goal.take() {
            ui.remove(goal);
        }
        // Another list of the page may have the row that is carried.
        if let Some(body) = rows.body.get()
            && entered
            && ui.dragged().is_some_and(|row| ui.parent(row) == Some(body))
        {
            // A line is no more than its border.
            let Look { goal, radius, .. } = *rows.look.get();
            let el =
                div().absolute().ignore_pointer().access_hidden().rounded(radius).border(LINE / 2.).border_color(goal);
            if let Some(goal) = ui.append(body, el) {
                rows.goal.set(Some(goal));
                follow(&list, ui, goal);
            }
        }
    })
    .on_drop(move |ui, _, carried: &Carried, drop| {
        let list = list();
        let rows = list.rows();
        if carried.0.get() == rows.body.get()
            && let Some(spot) = rows.spot(ui, drop.pos)
        {
            list.moved(ui, spot);
        }
    })
}

/// Has `goal`, a node, show where the carried rows would go now, and again until it is removed.
fn follow<L: Listed>(list: &Rc<L>, ui: &mut Ui, goal: NodeId) {
    let rows = list.rows();
    if let (Some(view), Some(pointer)) = (rows.view.get(), ui.pointer()) {
        scroll_near_edge(ui, view, pointer.y);
        let place = rows.spot(ui, pointer).and_then(|spot| list.goal(spot));
        let GridShape { height, top, side, .. } = rows.shape;
        ui.set_opacity(goal, if place.is_some() { 1. } else { 0. });
        let (y, left, h) = match place {
            Some(Goal::Line { before, left }) => {
                let y = top + before as f32 * height - LINE / 2.;
                let last = top + rows.count.get() as f32 * height - LINE;
                (y.min(last).max(0.), left, LINE)
            }
            Some(Goal::Frame(row)) => (top + row as f32 * height, 0., height),
            None => (0., 0., LINE),
        };
        ui.set_style(goal, |s| {
            s.inset.top = LengthPercentageAuto::Length(y);
            s.inset.left = LengthPercentageAuto::Length(side + left);
            s.inset.right = LengthPercentageAuto::Length(side);
            s.size.height = Dimension::Length(h);
        });
    }
    let list = list.clone();
    ui.after(goal, FOLLOW, move |ui, goal| follow(&list, ui, goal));
}

/// Scrolls the view when `y`, where the pointer is, is near to its top or its bottom: the nearer, the faster.
fn scroll_near_edge(ui: &mut Ui, view: NodeId, y: f32) {
    let (Some(bounds), Some(at)) = (ui.drawn_bounds(view), ui.scroll_y(view)) else { return };
    let edge = EDGE.min(bounds.h / 4.);
    let (above, below) = ((bounds.y + edge - y).max(0.), (y - bounds.bottom() + edge).max(0.));
    let by = (below - above) / edge.max(1.) * FASTEST;
    if by != 0. {
        ui.scroll_to(view, at + by);
        ui.layout();
    }
}

/// The view of `list`, which scrolls down. Its parent gives it a size. `update` brings the rows in line with what it shows.
pub(crate) fn view<L: Listed>(list: &L, update: impl Fn(&mut Ui) + 'static) -> El {
    let rows = list.rows();
    div()
        .slot(&rows.view)
        .role(Role::List)
        .flex_1()
        .min_w_0()
        .min_h_0()
        .overflow_y_scroll()
        .on_scroll_metrics(move |ui, _, _| update(ui))
        .child(list.body(div().slot(&rows.body).relative().flex_shrink_0()))
}

/// Brings the rows in line with the scroll, the size of the view and the items.
pub(crate) fn update<L: Listed>(list: &Rc<L>, ui: &mut Ui) {
    let rows = list.rows();
    let Some(body) = rows.body.get() else { return };
    let Ok(mut grid) = rows.grid.try_borrow_mut() else { return };
    let grid = grid.get_or_insert_with(|| {
        let mut grid = VirtualGrid::new(body, rows.shape);
        grid.set_count(rows.count.get());
        grid
    });
    let mut make = |_: &mut Ui| {
        let (look, (el, parts)) = (rows.look.get(), list.make());
        let index = Rc::new(Cell::new(usize::MAX));
        let (pressed, at) = (list.clone(), index.clone());
        let (clicked, up) = (list.clone(), index.clone());
        let el = el.when(list.moves(), |el| {
            el.drag_value(Carried(list.rows().body.clone())).on_click(move |ui, _| {
                let rows = clicked.rows();
                if rows.pending.take() == Some(up.get()) {
                    let picked = pick(&clicked, ui, up.get(), How::Only);
                    clicked.picked(ui, picked);
                }
            })
        });
        let el = el.role(Role::ListItem).rounded(look.radius).hover_bg(look.hover).on_press(move |ui, _, press| {
            if press.button == organza::PointerButton::Primary {
                pressed.press(ui, at.get(), press);
            }
            false
        });
        (el, Row { index, parts })
    };
    grid.update(ui, &mut make, &mut |ui, cell| {
        cell.state.index.set(cell.index);
        rows.mark(ui, cell.node, rows.chosen.borrow().contains(cell.index));
        list.fill(ui, &cell.state.parts, cell.index);
    });
}

/// The items changed: there are `count` now, and `at` is the chosen one.
pub(crate) fn reset<L: Listed>(list: &Rc<L>, ui: &mut Ui, count: usize, at: Option<usize>) {
    reset_to(list, ui, count, at, at.map_or(Ranges::default(), |at| Ranges::of(at..at + 1)));
}

/// The items changed: there are `count` now, the user is at `at`, and `chosen` are the chosen ones.
pub(crate) fn reset_to<L: Listed>(list: &Rc<L>, ui: &mut Ui, count: usize, at: Option<usize>, mut chosen: Ranges) {
    let rows = list.rows();
    let at = at.filter(|&at| at < count);
    chosen.clip(count);
    rows.count.set(count);
    rows.at.set(at);
    rows.from.set(at);
    rows.pending.set(None);
    rows.chosen.replace(chosen);
    if let Ok(mut grid) = rows.grid.try_borrow_mut()
        && let Some(grid) = grid.as_mut()
    {
        grid.set_count(count);
    }
    update(list, ui);
}

/// Has the rows made anew in the look of `next`. An update or a reset has to follow.
pub(crate) fn renew<L: Listed>(list: &L, ui: &mut Ui, next: &L) {
    let rows = list.rows();
    rows.look.take(&next.rows().look);
    if let Ok(mut grid) = rows.grid.try_borrow_mut()
        && let Some(mut grid) = grid.take()
    {
        grid.clear(ui);
    }
}

/// Makes `at` the chosen row and scrolls it into view. Returns whether it is another one.
pub(crate) fn choose<L: Listed>(list: &Rc<L>, ui: &mut Ui, at: Option<usize>) -> bool {
    let rows = list.rows();
    let at = at.filter(|&at| at < rows.count.get());
    let before = rows.at.replace(at);
    rows.from.set(at);
    put(list, ui, at.map_or(Ranges::default(), |at| Ranges::of(at..at + 1)));
    reveal(list, ui, at);
    before != at
}

/// Makes `chosen` the chosen rows. Returns whether they are other ones.
pub(crate) fn put<L: Listed>(list: &Rc<L>, ui: &mut Ui, chosen: Ranges) -> bool {
    let rows = list.rows();
    let before = rows.chosen.replace(chosen);
    let chosen = rows.chosen.borrow();
    if let Ok(grid) = rows.grid.try_borrow()
        && let Some(grid) = grid.as_ref()
    {
        for cell in grid.cells() {
            let on = chosen.contains(cell.index);
            if on != before.contains(cell.index) {
                rows.mark(ui, cell.node, on);
            }
        }
    }
    before != *chosen
}

/// Scrolls the row into view.
pub(crate) fn reveal<L: Listed>(list: &Rc<L>, ui: &mut Ui, row: Option<usize>) {
    if let Ok(mut grid) = list.rows().grid.try_borrow_mut()
        && let (Some(grid), Some(row)) = (grid.as_mut(), row)
    {
        grid.reveal(ui, row);
    }
}

/// The user goes to the row `to`, which is chosen as `how` says and scrolled into view.
pub(crate) fn pick<L: Listed>(list: &Rc<L>, ui: &mut Ui, to: usize, how: How) -> Picked {
    let rows = list.rows();
    let from = rows.from.get().or(rows.at.get()).unwrap_or(to);
    let up_to = from.min(to)..from.max(to) + 1;
    let mut chosen = rows.chosen();
    match how {
        How::Only => chosen = Ranges::of(to..to + 1),
        How::Toggle => chosen.toggle(to),
        How::Extend => chosen = Ranges::of(up_to),
        How::Add => chosen.add(up_to),
    }
    let stays = matches!(how, How::Extend | How::Add);
    let before = rows.selected();
    rows.at.set(Some(to));
    rows.from.set(Some(if stays { from } else { to }));
    let other = put(list, ui, chosen);
    reveal(list, ui, Some(to));
    let now = rows.selected();
    Picked { to: now.filter(|_| now != before), rows: other }
}

/// A press on the row `to` with `modifiers`. Of several chosen rows that can be carried away it chooses that one at
/// the release.
pub(crate) fn press<L: Listed>(list: &Rc<L>, ui: &mut Ui, to: usize, modifiers: KeyModifiers) -> Picked {
    let rows = list.rows();
    let how = rows.how(modifiers);
    rows.pending.set(None);
    let is_one_of_several = rows.chosen.borrow().contains(to) && rows.chosen.borrow().len() > 1;
    if how == How::Only && list.moves() && is_one_of_several {
        let before = rows.at.replace(Some(to));
        rows.pending.set(Some(to));
        return Picked { to: (before != Some(to)).then_some(to), rows: false };
    }
    pick(list, ui, to, how)
}

/// The keys that go from row to row, with Shift too when several can be chosen, and the one that chooses all.
/// None for another key.
pub(crate) fn key<L: Listed>(list: &Rc<L>, ui: &mut Ui, key: &Key) -> Option<Picked> {
    let rows = list.rows();
    let all = Key { name: "a".into(), command: true, ..Default::default() };
    if rows.many.get() && rows.count.get() > 0 && key.is_press_of(&all) {
        let before = rows.selected();
        rows.at.set(rows.at.get().or(Some(0)));
        let other = put(list, ui, Ranges::of(0..rows.count.get()));
        let now = rows.selected();
        return Some(Picked { to: now.filter(|_| now != before), rows: other });
    }
    let (to, how) = rows.go(key)?;
    Some(pick(list, ui, to, how))
}

/// Which way Option with Up or Down moves the chosen rows: true is down. None for another key.
pub(crate) fn shift_by(key: &Key) -> Option<bool> {
    let is_option = key.modifiers() == (KeyModifiers { option: true, ..Default::default() });
    match key.name.as_str() {
        "up" if is_option => Some(false),
        "down" if is_option => Some(true),
        _ => None,
    }
}

/// The place of an icon before the words of a row. It is no node until a row has an icon.
#[derive(Default)]
pub(crate) struct Picture {
    holder: Cell<Option<NodeId>>,
    icon: Cell<Option<NodeId>>,
}

impl Picture {
    /// Shows `icon`, or none, in `ink` before the last child of `row`. The place keeps its width without one when
    /// `keeps` is true.
    pub fn show(&self, ui: &mut Ui, row: NodeId, ink: Color, icon: Option<IconId>, keeps: bool) {
        if self.holder.get().is_none() && (icon.is_some() || keeps) {
            let holder = div().flex_shrink_0().w(ICON + ICON_GAP).h(ICON).access_hidden().text_color(ink);
            self.holder.set(ui.insert(row, ui.children(row).len().saturating_sub(1), holder));
        }
        let Some(holder) = self.holder.get() else { return };
        let shows = if icon.is_some() || keeps { Display::Flex } else { Display::None };
        ui.set_style(holder, |s| s.display = shows);
        ui.set_opacity(holder, if icon.is_some() { 1. } else { 0. });
        match (icon, self.icon.get()) {
            (Some(icon), Some(node)) => ui.set_icon(node, icon),
            (Some(icon), None) => self.icon.set(ui.append(holder, organza::icon(icon).size(ICON))),
            (None, _) => {}
        }
    }
}

/// The label of a row of text: one line, cut at the end.
pub(crate) fn label(theme: &Theme, slot: &Slot) -> El {
    organza::text("").slot(slot).truncate().min_w_0().text_size(theme.text_size).text_color(theme.text)
}
