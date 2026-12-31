//! Trees: rows that open and close what is under them, such as folders.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use organza::{Canvas, El, IconId, Key, Lasting, Local, PressEvent, Slot, Ui, canvas, div};

use crate::Theme;
use crate::callback::Callback;
use crate::chosen::Ranges;
use crate::kept::{Handle, Kept, OnPage};
use crate::rows::{self, Goal, How, Listed, Listing, Picked, Picture, Rows, Spot};
use crate::select::chevron;
use crate::theme::DISABLED;
use crate::value::Given;

/// The height of a row.
const ROW: f32 = 28.;
/// The space around the rows.
const INSET: f32 = 4.;
/// How much further in an item stands than the one that holds it.
const INDENT: f32 = 16.;
/// The space before the arrow of the outermost items.
const START: f32 = 8.;
/// The width of the box of the arrow.
const ARROW: f32 = 16.;
/// The turn of the arrow of a closed item, in degrees: it points right, and down when open.
const CLOSED: f32 = -90.;

/// An item of a [`Tree`], with the items under it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TreeItem {
    id: usize,
    label: String,
    icon: Option<IconId>,
    open: bool,
    folder: bool,
    children: Vec<TreeItem>,
}

impl TreeItem {
    /// An item with `label`. The tree calls it by `id`, a number that the app picks: another one for each item.
    pub fn new(id: usize, label: impl Into<String>) -> TreeItem {
        TreeItem { id, label: label.into(), ..Default::default() }
    }

    /// Puts `item` under this one, after those that are there.
    pub fn child(mut self, item: TreeItem) -> TreeItem {
        self.children.push(item);
        self
    }

    /// Puts `items` under this one, after those that are there.
    pub fn children(mut self, items: impl IntoIterator<Item = TreeItem>) -> TreeItem {
        self.children.extend(items);
        self
    }

    /// Puts an icon before the label.
    pub fn icon(self, icon: IconId) -> TreeItem {
        TreeItem { icon: Some(icon), ..self }
    }

    /// Makes it an item that can hold others also while nothing is under it: it has an arrow, and the user can put
    /// items into it, see [`Tree::on_move`]. One with items under it is so without this.
    pub fn folder(self) -> TreeItem {
        TreeItem { folder: true, ..self }
    }

    /// Shows what is under the item from the start.
    pub fn open(self) -> TreeItem {
        TreeItem { open: true, ..self }
    }
}

/// Where the user puts items of a [`Tree`], by the id of another item: see [`Tree::on_move`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreePlace {
    /// Above the item, under what holds that.
    Before(usize),
    /// Below the item and all that is under it, under what holds that.
    After(usize),
    /// Under the item, after those that are there.
    Into(usize),
}

/// An item in the order of the tree, open or not.
struct Item {
    id: usize,
    label: String,
    icon: Option<IconId>,
    /// Whether others can be under it.
    folder: bool,
    depth: usize,
    open: Cell<bool>,
    /// Where the items under it end: they are the ones from the next to this.
    end: usize,
}

/// Puts `items` and all under them into `out`, in the order of the tree.
fn flatten(items: Vec<TreeItem>, depth: usize, out: &mut Vec<Item>) {
    for item in items {
        let at = out.len();
        let TreeItem { id, label, icon, .. } = item;
        let folder = item.folder || !item.children.is_empty();
        out.push(Item { id, label, icon, folder, depth, open: Cell::new(item.open), end: 0 });
        flatten(item.children, depth + 1, out);
        out[at].end = out.len();
    }
}

/// The ids of the items to move, and where they go.
type Move = (Vec<usize>, TreePlace);

/// What the app gave to a tree, and what the user did with it. It outlives the nodes, which are made anew for each page
/// that the tree comes to.
struct Source {
    theme: Given<Theme>,
    items: RefCell<Vec<Item>>,
    /// The items that no closed one hides.
    shown: RefCell<Vec<usize>>,
    listing: Rc<Listing>,
    on_select: RefCell<Option<Callback<usize>>>,
    on_select_items: RefCell<Option<Callback<Vec<usize>>>>,
    on_move: RefCell<Option<Callback<Move>>>,
    on_open: RefCell<Option<Callback<usize>>>,
}

struct State {
    source: Rc<Kept<Source, State>>,
    rows: Rows<Parts>,
}

/// The parts of a row.
struct Parts {
    row: Slot,
    arrow: Slot,
    picture: Picture,
    label: Slot,
}

/// Items under items. Make one with [`Theme::tree`], say what it does with the
/// `on_` methods, and put its [`Tree::el`] on the page, with a height. A
/// clone is the same tree.
///
/// ```
/// use organza::{Ui, div, size, text::FakeText};
/// use organza_widgets::{Theme, TreeItem};
///
/// let src = TreeItem::new(1, "src").open().child(TreeItem::new(2, "main.rs"));
/// let tree = Theme::light().tree([src, TreeItem::new(3, "Cargo.toml")]).on_select(|_, id| println!("{id}"));
/// let page = div().size_full().flex_col().child(tree.el().flex_1());
/// let mut ui = Ui::new(Box::new(FakeText::default()), size(320., 200.), 1., page);
/// tree.select(&mut ui, Some(2));
/// assert_eq!(tree.selected(), Some(2));
/// ```
#[derive(Clone)]
pub struct Tree(Handle<Source, State>);

impl Theme {
    /// A tree of `items`. Only the rows in view are nodes, so it serves tens of thousands. See [`Tree`].
    pub fn tree(&self, items: impl IntoIterator<Item = TreeItem>) -> Tree {
        let mut flat = Vec::new();
        flatten(items.into_iter().collect(), 0, &mut flat);
        let shown = shown(&flat);
        Tree(Handle::new(Source {
            theme: Given::new(self.clone()),
            items: RefCell::new(flat),
            listing: Listing::new(shown.len(), None),
            shown: RefCell::new(shown),
            on_select: RefCell::default(),
            on_select_items: RefCell::default(),
            on_move: RefCell::default(),
            on_open: RefCell::default(),
        }))
    }
}

/// The items that no closed one hides.
fn shown(items: &[Item]) -> Vec<usize> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(item) = items.get(at) {
        out.push(at);
        at = if item.open.get() { at + 1 } else { item.end };
    }
    out
}

impl Tree {
    /// Calls `f` with the id of the item that the user selects, by a press or with the arrow keys.
    pub fn on_select(self, f: impl FnMut(&mut Ui, usize) + 'static) -> Tree {
        *self.0.get().on_select.borrow_mut() = Some(Callback::new(f));
        self
    }

    /// Lets the user select several items, and calls `f` with the ids of all
    /// that are selected, from the top down, when other ones are, also when an
    /// item that holds some is closed and selected instead of them. A press with
    /// Command, or Control on Windows and Linux, adds an item or takes it out,
    /// one with Shift selects up to it, and so do Shift and the arrow keys.
    /// Command-A selects all that show. [`Tree::on_select`] hears of the item
    /// that the user is at.
    pub fn on_select_items(self, f: impl FnMut(&mut Ui, Vec<usize>) + 'static) -> Tree {
        self.0.get().listing.many.set(true);
        *self.0.get().on_select_items.borrow_mut() = Some(Callback::new(f));
        self
    }

    /// Lets the user put the selected items in another place: by a drag, with a
    /// line or a frame where they go, or with Option (Alt) and Up or Down among
    /// those beside them. `f` gets their ids, from the top down, and the place,
    /// moves them in the app's own data and gives the tree its new items with
    /// [`Tree::set_items`], which keeps them selected. What is under an item
    /// moves with it: its id is not among those. An item cannot go into itself
    /// or what is under it. Only what holds items, and a [`TreeItem::folder`],
    /// takes them in.
    pub fn on_move(self, mut f: impl FnMut(&mut Ui, Vec<usize>, TreePlace) + 'static) -> Tree {
        *self.0.get().on_move.borrow_mut() = Some(Callback::new(move |ui: &mut Ui, (ids, place)| f(ui, ids, place)));
        self
    }

    /// Calls `f` with the id of the item that the user opens, by a double press or with Enter, when it holds no others.
    pub fn on_open(self, f: impl FnMut(&mut Ui, usize) + 'static) -> Tree {
        *self.0.get().on_open.borrow_mut() = Some(Callback::new(f));
        self
    }

    /// The tree for the page. It has one place there, and the app gives it a
    /// height. Up, Down, Home, End, Page Up and Page Down go through the rows.
    /// Right opens an item, or goes to the first one under it, and Left closes
    /// it, or goes to the one that holds it. A letter goes to the next row that
    /// starts with it. A tree that leaves the page and comes back is as the user
    /// left it.
    pub fn el(&self) -> El {
        let state = self.0.draw(State::new);
        let (theme, shared) = (state.rows.theme(), Local::of(&state));
        let (rows, keys) = (shared.clone(), shared.clone());
        let view = rows::view(&*state, move || rows.get())
            .focusable()
            .rounded(theme.radius)
            .focus_ring(theme.focus, 2., -2.)
            .on_key(move |ui, _, key| keys.get().key(ui, key));
        let moved = shared.clone();
        let view = if state.moves() { rows::movable(move || moved.get(), view) } else { view };
        theme.thumbed(&state.rows.view, view).local(&shared).min_w_0().min_h_0().disabled_opacity(DISABLED)
    }

    /// Shows other items. An item that was there before, by its id, stays open or closed, and selected.
    pub fn set_items(&self, ui: &mut Ui, items: impl IntoIterator<Item = TreeItem>) {
        let mut flat = Vec::new();
        flatten(items.into_iter().collect(), 0, &mut flat);
        let chosen = self.0.get().take(flat);
        self.page(ui).show(ui, chosen);
    }

    /// The id of the selected item. Of several it is the one that the user went to last.
    pub fn selected(&self) -> Option<usize> {
        let source = self.0.get();
        let at = *source.shown.borrow().get(source.listing.selected()?)?;
        Some(source.items.borrow()[at].id)
    }

    /// The ids of the selected items, from the top down.
    pub fn selected_items(&self) -> Vec<usize> {
        self.0.get().ids(&self.0.get().chosen().all)
    }

    /// Selects the items `ids` and no other ones, opens those that hold them
    /// and scrolls to the first of them. It calls neither `on_select` nor
    /// `on_select_items`. A tree without [`Tree::on_select_items`] takes the first one alone.
    pub fn select_items(&self, ui: &mut Ui, ids: impl IntoIterator<Item = usize>) {
        let mut all = self.0.get().find_all(&ids.into_iter().collect());
        if !self.0.get().listing.many.get() {
            all.truncate(1);
        }
        self.choose(ui, all);
    }

    /// Selects the item `id`, opens those that hold it and scrolls it into
    /// view, or selects none. It does not call `on_select`.
    pub fn select(&self, ui: &mut Ui, id: Option<usize>) {
        self.choose(ui, Vec::from_iter(id.and_then(|id| self.0.get().find(id))));
    }

    /// Selects the items at `all`, shows them and goes to the first one.
    fn choose(&self, ui: &mut Ui, all: Vec<usize>) {
        self.0.get().open_to(&all);
        let page = self.page(ui);
        page.show(ui, Chosen { at: all.first().copied(), all });
        rows::reveal(&page, ui, page.rows.at());
    }

    /// The nodes that show it, or some that are on no page.
    fn page(&self, ui: &Ui) -> Rc<State> {
        self.0.page(ui, State::new)
    }
}

/// The items that are selected, by their places among all.
#[derive(Default)]
struct Chosen {
    /// The one that the user is at.
    at: Option<usize>,
    /// All, from the top down.
    all: Vec<usize>,
}

impl Source {
    /// Holds `items` from now on, open or closed as they were before. Returns those that are selected.
    fn take(&self, items: Vec<Item>) -> Chosen {
        let chosen = self.chosen();
        let old = self.items.replace(items);
        let ids: HashSet<usize> = chosen.all.iter().map(|&at| old[at].id).collect();
        let was: HashMap<usize, bool> = old.iter().map(|item| (item.id, item.open.get())).collect();
        for item in &*self.items.borrow() {
            if let Some(&open) = was.get(&item.id) {
                item.open.set(open);
            }
        }
        Chosen { at: chosen.at.and_then(|at| self.find(old[at].id)), all: self.find_all(&ids) }
    }

    fn chosen(&self) -> Chosen {
        let shown = self.shown.borrow();
        Chosen { at: self.at(), all: self.listing.chosen().iter().filter_map(|row| shown.get(row).copied()).collect() }
    }

    /// Opens what holds the items at `all`.
    fn open_to(&self, all: &[usize]) {
        let items = self.items.borrow();
        let mut next = all.iter().copied().peekable();
        // An item holds the next one that is wanted when it ends after that.
        for (at, item) in items.iter().enumerate() {
            while next.next_if(|&wanted| wanted <= at).is_some() {}
            match next.peek() {
                Some(&wanted) if item.end > wanted => item.open.set(true),
                Some(_) => {}
                None => break,
            }
        }
    }

    /// The place of the selected item among all.
    fn at(&self) -> Option<usize> {
        self.shown.borrow().get(self.listing.at()?).copied()
    }

    fn find(&self, id: usize) -> Option<usize> {
        self.items.borrow().iter().position(|item| item.id == id)
    }

    fn find_all(&self, ids: &HashSet<usize>) -> Vec<usize> {
        let items = self.items.borrow();
        (0..items.len()).filter(|&at| ids.contains(&items[at].id)).collect()
    }

    /// Finds which items show, and returns the row of the one that the user is at and those of all that are `chosen`. One that
    /// a closed item hides gives way to that.
    fn find_shown(&self, chosen: Chosen) -> (Option<usize>, Ranges) {
        let shown = shown(&self.items.borrow());
        let row = |at: usize| shown.partition_point(|&item| item <= at).saturating_sub(1);
        let rows = (chosen.at.map(row), Ranges::from_rows(chosen.all.into_iter().map(row)));
        self.shown.replace(shown);
        rows
    }

    /// The ids of the items at `all`.
    fn ids(&self, all: &[usize]) -> Vec<usize> {
        let items = self.items.borrow();
        all.iter().map(|&at| items[at].id).collect()
    }

    /// Whether the item can hold others, and whether it is open.
    fn folder(&self, at: usize) -> (bool, bool) {
        let items = self.items.borrow();
        (items[at].folder, items[at].open.get())
    }

    /// The place of the item that holds the one at `at`.
    fn holder(&self, at: usize) -> Option<usize> {
        let items = self.items.borrow();
        let depth = items[at].depth.checked_sub(1)?;
        (0..at).rev().find(|&up| items[up].depth == depth)
    }

    /// The selected items without those under another one of them, which move with that.
    fn moved_items(&self) -> Vec<usize> {
        let items = self.items.borrow();
        let mut end = 0;
        let mut out = self.chosen().all;
        out.retain(|&at| {
            let is_outer = at >= end;
            end = if is_outer { items[at].end } else { end };
            is_outer
        });
        out
    }

    /// Whether the selected items would be somewhere else at `place`, given by the place of an item among all.
    fn would_move(&self, place: TreePlace) -> bool {
        let moved = self.moved_items();
        let items = self.items.borrow();
        let (TreePlace::Before(to) | TreePlace::After(to) | TreePlace::Into(to)) = place;
        // Not into itself or beside itself.
        if moved.is_empty() || moved.iter().any(|&at| (at..items[at].end).contains(&to)) {
            return false;
        }
        let (holder, at) = match place {
            TreePlace::Before(to) => (self.holder(to), to),
            TreePlace::After(to) => (self.holder(to), items[to].end),
            TreePlace::Into(to) => (Some(to), items[to].end),
        };
        let is_run =
            moved.windows(2).all(|two| items[two[0]].end == two[1] && items[two[0]].depth == items[two[1]].depth);
        let ends = [moved[0], items[moved[moved.len() - 1]].end];
        !(is_run && ends.contains(&at) && holder == self.holder(moved[0]))
    }

    /// Where items that are let go at `spot` go, by the place of an item among all, and what shows that.
    fn place(&self, spot: Spot) -> Option<(TreePlace, Goal)> {
        let (items, shown) = (self.items.borrow(), self.shown.borrow());
        let left = |depth: usize| START + depth as f32 * INDENT;
        let line = |before: usize, at: usize| Goal::Line { before, left: left(items[at].depth) };
        let row = spot.row.max(0.) as usize;
        let Some(&at) = shown.get(row) else {
            // Below all rows is after the last of the outermost items.
            let last = shown.iter().rev().copied().find(|&at| items[at].depth == 0)?;
            return Some((TreePlace::After(last), line(shown.len(), last)));
        };
        let (item, part) = (&items[at], spot.row.max(0.).fract());
        // The middle of an item that can hold others is a place in it.
        let edge = if item.folder { 0.25 } else { 0.5 };
        if part < edge {
            return Some((TreePlace::Before(at), line(row, at)));
        }
        if part < 1. - edge {
            return Some((TreePlace::Into(at), Goal::Frame(row)));
        }
        if item.open.get() && item.end > at + 1 {
            return Some((TreePlace::Before(at + 1), line(row + 1, at + 1)));
        }
        // Below the last item of a folder is also the place below that folder, further to the left.
        let mut after = at;
        while spot.x < left(items[after].depth)
            && let Some(holder) = self.holder(after)
            && items[holder].end == item.end
        {
            after = holder;
        }
        Some((TreePlace::After(after), line(row + 1, after)))
    }
}

impl State {
    fn new(source: Rc<Kept<Source, State>>) -> State {
        State {
            rows: Rows::new(&source.theme.get(), source.theme.get().row_height(ROW), INSET, source.listing.clone()),
            source,
        }
    }

    /// Finds the rows again, with `chosen` selected.
    fn show(self: &Rc<Self>, ui: &mut Ui, chosen: Chosen) {
        let (at, all) = self.source.find_shown(chosen);
        let count = self.source.shown.borrow().len();
        rows::reset_to(self, ui, count, at, all);
    }

    fn move_to(&self, ui: &mut Ui, place: TreePlace) {
        if !self.source.would_move(place) {
            return;
        }
        let (ids, place) = {
            let items = self.source.items.borrow();
            let place = match place {
                TreePlace::Before(at) => TreePlace::Before(items[at].id),
                TreePlace::After(at) => TreePlace::After(items[at].id),
                TreePlace::Into(at) => TreePlace::Into(items[at].id),
            };
            (self.source.moved_items().into_iter().map(|at| items[at].id).collect(), place)
        };
        if let Some(on_move) = &*self.source.on_move.borrow() {
            on_move.call(ui, (ids, place));
        }
    }

    /// Moves the selected items one place down or up among those beside them, when all are held by the same one.
    fn shift(&self, ui: &mut Ui, down: bool) {
        let moved = self.source.moved_items();
        let (Some(&first), Some(&last)) = (moved.first(), moved.last()) else { return };
        let holder = self.source.holder(first);
        if moved.iter().any(|&at| self.source.holder(at) != holder) {
            return;
        }
        let place = {
            let items = self.source.items.borrow();
            let beside = |at: &usize| items[*at].depth == items[first].depth;
            if down {
                let end = holder.map_or(items.len(), |holder| items[holder].end);
                Some(items[last].end).filter(|&next| next < end).map(TreePlace::After)
            } else {
                let start = holder.map_or(0, |holder| holder + 1);
                (start..first).rev().find(beside).map(TreePlace::Before)
            }
        };
        if let Some(place) = place {
            self.move_to(ui, place);
        }
    }

    fn turn(self: &Rc<Self>, ui: &mut Ui, at: usize, open: bool) {
        let before = self.source.chosen();
        let all = before.all.clone();
        self.source.items.borrow()[at].open.set(open);
        self.show(ui, before);
        // What a closed item holds is not selected any more: that one is instead.
        self.picked(ui, Picked { to: None, rows: self.source.chosen().all != all });
    }

    fn select(self: &Rc<Self>, ui: &mut Ui, row: usize) {
        let picked = rows::pick(self, ui, row, How::Only);
        self.picked(ui, picked);
    }

    /// Turns a folder over, and tells the app of another item.
    fn open(self: &Rc<Self>, ui: &mut Ui, at: usize) {
        let (folder, open) = self.source.folder(at);
        if folder {
            self.turn(ui, at, !open);
        } else if let Some(on_open) = &*self.source.on_open.borrow() {
            let id = self.source.items.borrow()[at].id;
            on_open.call(ui, id);
        }
    }

    fn key(self: &Rc<Self>, ui: &mut Ui, key: &Key) -> bool {
        if let Some(picked) = rows::key(self, ui, key) {
            self.picked(ui, picked);
            return true;
        }
        if let Some(down) = rows::shift_by(key).filter(|_| self.moves()) {
            self.shift(ui, down);
            return true;
        }
        let (Some(row), Some(at)) = (self.rows.at(), self.source.at()) else { return false };
        if key.modifiers() != Default::default() {
            return false;
        }
        let (folder, open) = self.source.folder(at);
        match key.name.as_str() {
            "enter" => self.open(ui, at),
            "right" if folder && !open => self.turn(ui, at, true),
            "right" if self.source.items.borrow()[at].end > at + 1 => self.select(ui, row + 1),
            "left" if folder && open => self.turn(ui, at, false),
            "left" => {
                let holder = {
                    let (items, shown) = (self.source.items.borrow(), self.source.shown.borrow());
                    (0..row).rev().find(|&up| items[shown[up]].depth < items[at].depth)
                };
                if let Some(holder) = holder {
                    self.select(ui, holder);
                }
            }
            "right" => {}
            letter if letter.chars().count() == 1 => {
                let next = {
                    let (items, shown) = (self.source.items.borrow(), self.source.shown.borrow());
                    let starts = |&row: &usize| items[shown[row]].label.to_lowercase().starts_with(letter);
                    (row + 1..shown.len()).chain(0..row).find(starts)
                };
                if let Some(next) = next {
                    self.select(ui, next);
                }
            }
            _ => return false,
        }
        true
    }
}

impl OnPage for State {
    fn view(&self) -> &Slot {
        &self.rows.view
    }
}

impl Lasting for State {
    fn fits(&self, next: &Self) -> bool {
        self.source.fits(&next.source) && self.moves() == next.moves()
    }

    fn go_on(self: &Rc<Self>, ui: &mut Ui, next: &Rc<Self>) {
        let (this, new) = (&self.source, &next.source);
        // The ground has the theme of `next` already. In other places the tree keeps its look.
        let is_restyled = self.rows.go_on(ui, &next.rows);
        if !this.go_on(self, new, next) {
            if is_restyled {
                rows::update(self, ui);
            }
            return;
        }
        Callback::go_on_any(&this.on_select, &new.on_select);
        Callback::go_on_any(&this.on_select_items, &new.on_select_items);
        Callback::go_on_any(&this.on_move, &new.on_move);
        Callback::go_on_any(&this.on_open, &new.on_open);
        this.listing.chosen_by(&new.listing);
        let chosen = this.take(new.items.take());
        this.theme.take(&new.theme);
        self.show(ui, chosen);
    }
}

impl Listed for State {
    type Parts = Parts;

    fn rows(&self) -> &Rows<Parts> {
        &self.rows
    }

    fn elsewhere(&self, ui: &mut Ui, change: impl Fn(&Rc<State>, &mut Ui) + Clone + 'static) {
        self.source.elsewhere(ui, self, change);
    }

    fn make(&self) -> (El, Parts) {
        let (row, arrow, label) = (Slot::default(), Slot::default(), Slot::default());
        let parts = Parts { row, arrow, picture: Picture::default(), label };
        let theme = self.rows.theme();
        let ink = theme.muted;
        // It turns at once: a row shows other items as the view scrolls, and a slow turn would show then too.
        let arrow = canvas(move |c: &mut Canvas| chevron(c, ink)).slot(&parts.arrow).w(8.).h(5.);
        let arrow = div().flex_shrink_0().w(ARROW).flex().items_center().justify_center().child(arrow);
        let row = div()
            .slot(&parts.row)
            .flex_row()
            .items_center()
            .gap(4.)
            .pr(8.)
            .child(arrow)
            .child(rows::label(&theme, &parts.label).flex_1());
        (row, parts)
    }

    fn fill(&self, ui: &mut Ui, parts: &Parts, row: usize) {
        let (items, shown) = (self.source.items.borrow(), self.source.shown.borrow());
        let Some(item) = shown.get(row).map(|&at| &items[at]) else { return };
        let (Some(node), Some(arrow), Some(label)) = (parts.row.get(), parts.arrow.get(), parts.label.get()) else {
            return;
        };
        let folder = item.folder;
        let start = START + item.depth as f32 * INDENT;
        ui.set_style(node, |s| s.padding.left = organza::style::LengthPercentage::Length(start));
        ui.set_text(label, &item.label);
        parts.picture.show(ui, node, self.rows.theme().muted, item.icon, false);
        ui.set_paint(arrow, |p| {
            p.opacity = if folder { 1. } else { 0. };
            p.transform.rotate = if item.open.get() { 0. } else { CLOSED };
        });
        ui.set_access(node, |a| a.expanded = folder.then_some(item.open.get()));
    }

    fn press(self: &Rc<Self>, ui: &mut Ui, row: usize, press: PressEvent) {
        let picked = rows::press(self, ui, row, press.modifiers);
        self.picked(ui, picked);
        let at = self.source.at();
        let Some(at) = at.filter(|_| press.modifiers == Default::default()) else { return };
        let pointed = {
            let depth = self.source.items.borrow()[at].depth as f32;
            let left = self.rows.view.get().and_then(|view| ui.bounds(view)).map_or(0., |view| view.x);
            let x = press.pos.x - left - INSET - START - depth * INDENT;
            (0. ..ARROW).contains(&x)
        };
        // The arrow turns at once, and the rest of the row at a double press.
        if (pointed && self.source.folder(at).0) || press.count == 2 {
            self.open(ui, at);
        }
    }

    fn picked(&self, ui: &mut Ui, picked: Picked) {
        let id = picked
            .to
            .and_then(|row| self.source.shown.borrow().get(row).copied())
            .map(|at| self.source.items.borrow()[at].id);
        if let (Some(id), Some(on_select)) = (id, &*self.source.on_select.borrow()) {
            on_select.call(ui, id);
        }
        if let (true, Some(on_select_items)) = (picked.rows, &*self.source.on_select_items.borrow()) {
            let ids = self.source.ids(&self.source.chosen().all);
            on_select_items.call(ui, ids);
        }
    }

    fn moves(&self) -> bool {
        self.source.on_move.borrow().is_some()
    }

    fn goal(&self, spot: Spot) -> Option<Goal> {
        self.source.place(spot).filter(|&(place, _)| self.source.would_move(place)).map(|(_, goal)| goal)
    }

    fn moved(self: &Rc<Self>, ui: &mut Ui, spot: Spot) {
        if let Some((place, _)) = self.source.place(spot) {
            self.move_to(ui, place);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use organza::{AccessNode, Key, KeyModifiers, Point, Role, Ui, View, div, point};

    use super::{Tree, TreeItem, TreePlace};
    use crate::Theme;
    use crate::test_support::*;

    fn items() -> [TreeItem; 3] {
        let ui = TreeItem::new(2, "ui").child(TreeItem::new(3, "button.rs")).child(TreeItem::new(4, "tree.rs"));
        [
            TreeItem::new(1, "src").open().child(ui).child(TreeItem::new(5, "main.rs")),
            TreeItem::new(6, "tests").child(TreeItem::new(7, "all.rs")),
            TreeItem::new(8, "README.md"),
        ]
    }

    fn page(tree: &Tree) -> Ui {
        ui_with(div().flex_col().size_full().child(tree.el().h(200.)))
    }

    fn nodes(ui: &Ui) -> Vec<AccessNode> {
        let mut rows: Vec<_> = ui.access_tree().into_iter().filter(|n| n.role == Role::ListItem).collect();
        rows.sort_by_key(|n| n.index);
        rows
    }

    /// The rows from the top, with `>` before the selected one.
    fn rows(ui: &Ui) -> String {
        let row = |n: AccessNode| if n.selected { format!(">{}", n.label) } else { n.label };
        nodes(ui).into_iter().map(row).collect::<Vec<_>>().join(" ")
    }

    /// A tree of 30 folders with 9 files each.
    fn many(name: &str) -> Tree {
        many_in(&Theme::light(), name)
    }

    fn many_in(theme: &Theme, name: &str) -> Tree {
        let files = |of: usize| (1..10).map(move |i| TreeItem::new(of * 10 + i, format!("{name}{of}.{i}")));
        theme.tree((1..31).map(|of| TreeItem::new(of * 10, format!("{name}{of}")).children(files(of))))
    }

    fn scrolled(ui: &Ui) -> Option<f32> {
        ui.scroll_y(ui.access_tree().into_iter().find(|n| n.role == Role::List)?.id)
    }

    #[test]
    fn a_tree_that_comes_back_to_the_page_is_as_the_user_left_it() {
        let tree = many("a");
        let mut ui = page(&tree);
        tree.select(&mut ui, Some(125));
        ui.prepare();
        let (before, at, root) = (rows(&ui), scrolled(&ui), ui.root());
        assert!(before.contains(">a12.5") && at > Some(0.));
        ui.clear_children(root);
        settle(&mut ui);
        ui.append(root, div().flex_col().size_full().child(tree.el().h(200.)));
        settle(&mut ui);
        assert_eq!((rows(&ui), scrolled(&ui)), (before, at));
        tab(&mut ui);
        key(&mut ui, "left");
        assert_eq!(tree.selected(), Some(120), "and it hears of keys");
        ui.clear_children(root);
        tree.select(&mut ui, Some(301));
        ui.append(root, div().flex_col().size_full().child(tree.el().h(200.)));
        settle(&mut ui);
        assert!(rows(&ui).contains(">a30.1"), "what is selected meanwhile comes into view");
    }

    #[test]
    fn a_tree_hears_its_handle_after_an_element_of_it_was_thrown_away() {
        let tree = many("a");
        let mut ui = page(&tree);
        drop(tree.el());
        tree.select(&mut ui, Some(11));
        settle(&mut ui);
        assert!(rows(&ui).starts_with("a1 >a1.1 "), "{}", rows(&ui));
        drop(tree.el());
        tree.set_items(&mut ui, [TreeItem::new(1, "new")]);
        settle(&mut ui);
        assert_eq!(rows(&ui), "new");
    }

    #[test]
    fn of_two_trees_that_take_turns_in_one_place_each_keeps_its_items_and_what_is_open() {
        let trees = [many("a"), many("b")];
        let shown = trees.clone();
        let view = View::new(0, move |&at: &usize, _: &View<usize>| {
            div().flex_col().size_full().child(shown[at].el().h(200.))
        });
        let mut ui = ui_with(view.el());
        let turn = |ui: &mut Ui, to: usize| {
            view.update(ui, |at| *at = to);
            settle(ui);
        };
        trees[0].select(&mut ui, Some(11));
        ui.prepare();
        let first = rows(&ui);
        assert!(first.starts_with("a1 >a1.1 a1.2 "));
        turn(&mut ui, 1);
        assert!(rows(&ui).starts_with("b1 b2 b3 "), "{}", rows(&ui));
        assert_eq!((trees[0].selected(), trees[1].selected()), (Some(11), None));
        trees[1].select(&mut ui, Some(20));
        turn(&mut ui, 0);
        assert_eq!((rows(&ui), trees[0].selected()), (first, Some(11)));
        trees[1].set_items(&mut ui, [TreeItem::new(20, "new")]);
        assert!(rows(&ui).starts_with("a1 "));
        turn(&mut ui, 1);
        assert_eq!(rows(&ui), ">new");
    }

    #[test]
    fn a_tree_that_a_view_makes_anew_goes_on_and_answers_to_the_new_handle() {
        let last = Rc::new(RefCell::new(None));
        let held = last.clone();
        let view = View::new("a", move |name: &&str, _: &View<&str>| {
            let tree = many(name);
            held.replace(Some(tree.clone()));
            div().flex_col().size_full().child(tree.el().h(200.))
        });
        let mut ui = ui_with(view.el());
        let tree = || last.borrow().clone().expect("a tree");
        tree().select(&mut ui, Some(11));
        for name in ["b", "c"] {
            view.update(&mut ui, |now| *now = name);
            settle(&mut ui);
            assert!(rows(&ui).starts_with(&format!("{name}1 >{name}1.1 {name}1.2 ")), "{}", rows(&ui));
            assert_eq!(tree().selected(), Some(11));
        }
        tree().select(&mut ui, Some(12));
        assert!(rows(&ui).starts_with("c1 c1.1 >c1.2 "));
    }

    #[test]
    fn a_tree_that_a_view_makes_anew_in_other_colours_stays_where_it_is_scrolled_to() {
        let view = View::new(Theme::light(), |theme: &Theme, _: &View<Theme>| {
            div().flex_col().size_full().child(many_in(theme, "a").el().h(200.))
        });
        let mut ui = ui_with(view.el());
        let list = ui.access_tree().into_iter().find(|n| n.role == Role::List).unwrap().id;
        for (y, theme) in [(100., Theme::light()), (300., Theme::dark()), (200., Theme::light())] {
            ui.scroll_to(list, y);
            ui.prepare();
            view.update(&mut ui, |now| *now = theme);
            settle(&mut ui);
            assert_eq!(scrolled(&ui), Some(y));
        }
    }

    #[test]
    fn a_tree_on_the_page_and_in_a_dialog_shows_each_change_in_both() {
        let last = Rc::new(RefCell::new(None));
        let held = last.clone();
        let view = View::new(Theme::light(), move |theme: &Theme, _: &View<Theme>| {
            let tree = many_in(theme, "a");
            held.replace(Some(tree.clone()));
            div().flex_col().child(tree.el().h(150.))
        });
        let mut ui = ui_with(view.el());
        let tree = || last.borrow().clone().expect("a tree");
        let root = ui.root();
        ui.append(root, div().flex_col().child(tree().el().h(140.)));
        settle(&mut ui);
        let lists: Vec<_> = ui.access_tree().into_iter().filter(|n| n.role == Role::List).map(|n| n.id).collect();
        for (list, y) in lists.iter().zip([140., 100.]) {
            ui.scroll_to(*list, y);
        }
        settle(&mut ui);
        tree().select(&mut ui, Some(70));
        // The rows on the page are made anew in other colours. Each list stays where it is.
        view.update(&mut ui, |now| *now = Theme::dark());
        settle(&mut ui);
        assert_eq!(lists.iter().map(|&list| ui.scroll_y(list).unwrap()).collect::<Vec<_>>(), [140., 100.]);
        let chosen = nodes(&ui).into_iter().filter(|n| n.selected).map(|n| ui.paint(n.id).unwrap().bg);
        assert_eq!(chosen.collect::<Vec<_>>(), [Theme::dark().pressed, Theme::light().pressed]);
        ui.set_viewport(organza::size(300., 280.), 1.);
        tree().set_items(&mut ui, items());
        settle(&mut ui);
        let twice = |ui: &Ui, rows: &[&str]| {
            let seen: Vec<_> =
                nodes(ui).into_iter().map(|n| if n.selected { format!(">{}", n.label) } else { n.label }).collect();
            let both: Vec<_> = rows.iter().flat_map(|&row| [row, row]).collect();
            assert_eq!(seen, both);
        };
        twice(&ui, &["src", "ui", "main.rs", "tests", "README.md"]);
        tree().select(&mut ui, Some(7));
        settle(&mut ui);
        twice(&ui, &["src", "ui", "main.rs", "tests", ">all.rs", "README.md"]);
        // The user closes the folder in one of them.
        for (list, rows) in lists.iter().zip([["src", "ui", "main.rs", ">tests", "README.md"]; 2]) {
            ui.focus(*list);
            key(&mut ui, "left");
            key(&mut ui, "left");
            settle(&mut ui);
            twice(&ui, &rows);
            key(&mut ui, "right");
            key(&mut ui, "right");
            settle(&mut ui);
            twice(&ui, &["src", "ui", "main.rs", "tests", ">all.rs", "README.md"]);
        }
    }

    #[test]
    fn a_tree_in_two_windows_shows_each_change_in_both() {
        let last = Rc::new(RefCell::new(None));
        let held = last.clone();
        let view = View::new(Theme::light(), move |theme: &Theme, _: &View<Theme>| {
            let tree = theme.tree(items());
            held.replace(Some(tree.clone()));
            div().flex_col().child(tree.el().h(200.))
        });
        let tree = || last.borrow().clone().expect("a tree");
        let mut windows = [ui_with(view.el()), ui_with(div())];
        let root = windows[1].root();
        windows[1].append(root, div().flex_col().children((0..5).map(|_| div().h(1.))).child(tree().el().h(200.)));
        hear(&mut windows);
        for at in [0, 1] {
            let list = windows[at].access_tree().into_iter().find(|n| n.role == Role::List).unwrap().id;
            windows[at].focus(list);
            key(&mut windows[at], "down");
            assert_eq!(rows(&windows[at]), [">src ui main.rs tests README.md", "src >ui main.rs tests README.md"][at]);
            hear(&mut windows);
            assert_eq!(rows(&windows[0]), rows(&windows[1]));
        }
        key(&mut windows[1], "right");
        hear(&mut windows);
        assert_eq!(rows(&windows[0]), "src >ui button.rs tree.rs main.rs tests README.md");
        // The rows are made anew in other colours in the window of the view.
        view.update(&mut windows[0], |now| *now = Theme::dark());
        windows[0].prepare();
        hear(&mut windows);
        for (ui, theme) in windows.iter().zip([Theme::dark(), Theme::light()]) {
            assert_eq!(rows(ui), "src >ui button.rs tree.rs main.rs tests README.md");
            let chosen = nodes(ui).into_iter().find(|n| n.selected).unwrap().id;
            assert_eq!(ui.paint(chosen).unwrap().bg, theme.pressed);
        }
    }

    #[test]
    fn it_shows_what_is_under_the_open_items_alone() {
        let mut ui = page(&Theme::light().tree(items()));
        assert_eq!(rows(&ui), "src ui main.rs tests README.md");
        let open: Vec<_> = nodes(&ui).into_iter().map(|n| n.expanded).collect();
        assert_eq!(open, [Some(true), Some(false), None, Some(false), None]);
        ui.prepare();
        assert!(!ui.wants_frame(), "it rests");
    }

    #[test]
    fn the_arrow_keys_open_close_and_go_in_and_out() {
        let (selected, opened) = (Log::default(), Log::default());
        let tree = Theme::light().tree(items()).on_select(logging(&selected)).on_open(logging(&opened));
        let mut ui = page(&tree);
        tab(&mut ui);
        for name in ["down", "down", "right"] {
            assert!(key(&mut ui, name), "{name}");
        }
        assert_eq!(rows(&ui), "src >ui button.rs tree.rs main.rs tests README.md");
        key(&mut ui, "right");
        key(&mut ui, "right");
        key(&mut ui, "enter");
        assert_eq!((tree.selected(), opened.borrow().as_slice()), (Some(3), &[3][..]));
        key(&mut ui, "left");
        key(&mut ui, "left");
        assert_eq!(rows(&ui), "src >ui main.rs tests README.md");
        key(&mut ui, "left");
        assert_eq!(rows(&ui), ">src ui main.rs tests README.md");
        key(&mut ui, "t");
        assert_eq!(tree.selected(), Some(6), "a letter goes to the next row that starts with it");
        assert_eq!(selected.borrow().as_slice(), [1, 2, 3, 2, 1, 6]);
    }

    #[test]
    fn a_press_on_the_arrow_turns_an_item_and_a_double_press_on_its_name_does_too() {
        let tree = Theme::light().tree(items());
        let mut ui = page(&tree);
        let row = nodes(&ui)[1].bounds;
        click(&mut ui, point(row.x + 8. + 16. + 8., row.y + 10.));
        assert_eq!(rows(&ui), "src >ui button.rs tree.rs main.rs tests README.md");
        let row = nodes(&ui)[5].bounds;
        let name = point(row.x + 60., row.y + 10.);
        click(&mut ui, name);
        assert_eq!(rows(&ui), "src ui button.rs tree.rs main.rs >tests README.md");
        click(&mut ui, name);
        assert_eq!(rows(&ui), "src ui button.rs tree.rs main.rs >tests all.rs README.md");
    }

    #[test]
    fn closing_an_item_selects_it_when_the_selected_one_was_in_it() {
        let tree = Theme::light().tree(items());
        let mut ui = page(&tree);
        tree.select(&mut ui, Some(4));
        ui.prepare();
        assert_eq!(rows(&ui), "src ui button.rs >tree.rs main.rs tests README.md", "it opens what holds the item");
        let row = nodes(&ui)[0].bounds;
        click(&mut ui, point(row.x + 8. + 8., row.y + 10.));
        assert_eq!(rows(&ui), ">src tests README.md");
    }

    #[test]
    fn other_items_keep_what_was_open_and_selected() {
        let tree = Theme::dark().tree(items());
        let mut ui = page(&tree);
        tree.select(&mut ui, Some(3));
        let mut other = items();
        other[1] = TreeItem::new(9, "benches");
        tree.set_items(&mut ui, other);
        ui.prepare();
        assert_eq!(rows(&ui), "src ui >button.rs tree.rs main.rs benches README.md");
        tree.set_items(&mut ui, []);
        ui.prepare();
        assert_eq!((rows(&ui).as_str(), tree.selected()), ("", None));
    }

    #[test]
    fn fifty_thousand_items_make_only_the_rows_in_view() {
        let folders = (0..500).map(|f| {
            TreeItem::new(f * 1000, format!("folder {f}"))
                .open()
                .children((1..100).map(|i| TreeItem::new(f * 1000 + i, format!("file {i}"))))
        });
        let tree = Theme::light().tree(folders);
        let mut ui = page(&tree);
        assert!(ui.node_count() < 70, "{} nodes", ui.node_count());
        tree.select(&mut ui, Some(499_099));
        ui.prepare();
        assert!(rows(&ui).ends_with(">file 99"));
    }

    const SHIFT: KeyModifiers = KeyModifiers { shift: true, control: false, option: false, command: false };
    const COMMAND: KeyModifiers = KeyModifiers { shift: false, control: false, option: false, command: true };

    /// The point `part` of the way down the row, right of its arrow.
    fn on(ui: &Ui, row: usize, part: f32) -> Point {
        let row = nodes(ui).into_iter().find(|n| n.index == Some(row)).expect("in view").bounds;
        point(row.x + 100., row.y + row.h * part)
    }

    fn press_row(ui: &mut Ui, row: usize, modifiers: KeyModifiers) {
        ui.set_modifiers(modifiers);
        click(ui, on(ui, row, 0.5));
        ui.set_modifiers(KeyModifiers::default());
    }

    fn option(ui: &mut Ui, name: &str) -> bool {
        ui.key(&Key { name: name.into(), option: true, ..Default::default() })
    }

    #[test]
    fn several_items_are_selected_by_their_ids_and_give_way_to_a_closed_one_that_holds_them() {
        let (one, all) = (Log::default(), Log::default());
        let tree = Theme::light().tree(items()).on_select(logging(&one)).on_select_items(logging(&all));
        let mut ui = page(&tree);
        press_row(&mut ui, 1, KeyModifiers::default());
        press_row(&mut ui, 4, COMMAND);
        press_row(&mut ui, 2, SHIFT);
        assert_eq!(*all.borrow(), [vec![2], vec![2, 8], vec![5, 6, 8]]);
        assert_eq!((one.borrow().as_slice(), tree.selected()), (&[2, 8, 5][..], Some(5)));
        tree.select_items(&mut ui, [4, 3, 8]);
        ui.prepare();
        assert_eq!(rows(&ui), "src ui >button.rs >tree.rs main.rs tests >README.md", "it opens what holds them");
        assert_eq!((tree.selected(), tree.selected_items()), (Some(3), vec![3, 4, 8]));
        tree.set_items(&mut ui, items());
        assert_eq!(tree.selected_items(), [3, 4, 8]);
        let arrow = nodes(&ui)[1].bounds;
        click(&mut ui, point(arrow.x + 8. + 16. + 8., arrow.y + 10.));
        assert_eq!(tree.selected_items(), [2]);
    }

    #[test]
    fn an_item_that_closes_over_selected_ones_tells_of_it() {
        let all = Log::default();
        let tree = Theme::light().tree(items()).on_select_items(logging(&all));
        let mut ui = page(&tree);
        press_row(&mut ui, 4, KeyModifiers::default());
        press_row(&mut ui, 2, COMMAND);
        press_row(&mut ui, 0, COMMAND);
        all.borrow_mut().clear();
        key(&mut ui, "left");
        assert_eq!((tree.selected_items(), all.borrow().as_slice()), (vec![1, 8], &[vec![1, 8]][..]));
        key(&mut ui, "right");
        key(&mut ui, "left");
        assert_eq!((tree.selected_items(), all.borrow().len()), (vec![1, 8], 1), "the same ones");
    }

    #[test]
    fn select_items_opens_no_more_than_what_holds_them() {
        let tree = Theme::light().tree(items()).on_select_items(|_, _| {});
        let mut ui = page(&tree);
        tree.select_items(&mut ui, [7, 1]);
        ui.prepare();
        assert_eq!(rows(&ui), ">src ui main.rs tests >all.rs README.md");
    }

    /// A tree of [`items`] with a folder "new" that holds nothing after them, and where the user has put what.
    fn moving() -> (Tree, Ui, Log<(Vec<usize>, TreePlace)>) {
        let moves: Log<(Vec<usize>, TreePlace)> = Log::default();
        let log = moves.clone();
        let tree = Theme::light()
            .tree(items().into_iter().chain([TreeItem::new(9, "new").folder()]))
            .on_select_items(|_, _| {})
            .on_move(move |_, ids, place| log.borrow_mut().push((ids, place)));
        let ui = page(&tree);
        (tree, ui, moves)
    }

    /// Carries the row `from` to a point.
    fn carry(ui: &mut Ui, from: usize, to: Point) {
        let from = on(ui, from, 0.5);
        press(ui, from);
        move_to(ui, to);
        release(ui, to);
    }

    #[test]
    fn several_items_on_the_page_and_in_a_dialog_are_selected_and_hidden_in_both_and_stay_for_a_page_later() {
        let (all, moves) = (Log::default(), Log::default());
        let log = moves.clone();
        let tree = Theme::light()
            .tree(items())
            .on_select_items(logging(&all))
            .on_move(move |_, ids, place| log.borrow_mut().push((ids, place)));
        let place = || div().h(150.).flex_col().child(tree.el().flex_1());
        let mut ui = ui_with(div().size_full().flex_col().children([place(), place()]));
        ui.set_viewport(organza::size(300., 300.), 1.);
        settle(&mut ui);
        let both = |ui: &Ui, wanted: &str| {
            let seen = |upper: bool| {
                let here = nodes(ui).into_iter().filter(|n| (n.bounds.y < 150.) == upper);
                let row = |n: AccessNode| if n.selected { format!(">{}", n.label) } else { n.label };
                here.map(row).collect::<Vec<_>>().join(" ")
            };
            assert_eq!([seen(true), seen(false)], [wanted, wanted]);
        };
        let at = |place: f32, row: f32| point(120., place * 150. + super::INSET + (row + 0.5) * super::ROW);
        click(&mut ui, at(0., 2.));
        ui.set_modifiers(COMMAND);
        click(&mut ui, at(1., 4.));
        click(&mut ui, at(0., 0.));
        ui.set_modifiers(KeyModifiers::default());
        both(&ui, ">src ui >main.rs tests >README.md");
        all.borrow_mut().clear();
        // The user closes what holds one of them.
        key(&mut ui, "left");
        settle(&mut ui);
        both(&ui, ">src tests >README.md");
        assert_eq!(*all.borrow(), [vec![1, 8]]);
        // They are carried in the second place.
        press(&mut ui, at(1., 2.));
        move_to(&mut ui, at(1., 1.));
        release(&mut ui, at(1., 1.));
        assert_eq!(*moves.borrow(), [(vec![1, 8], TreePlace::Into(6))]);
        both(&ui, ">src tests >README.md");
        let root = ui.root();
        ui.clear_children(root);
        tree.set_items(&mut ui, items());
        ui.append(root, div().size_full().flex_col().children([place(), place()]));
        settle(&mut ui);
        both(&ui, ">src tests >README.md");
    }

    #[test]
    fn several_items_in_two_windows_are_selected_hidden_and_moved_in_both() {
        let shown = Rc::new(RefCell::new(None::<Tree>));
        let change = shown.clone();
        let tree = Theme::light().tree(items()).on_select_items(|_, _| {}).on_move(move |ui, ids, place| {
            assert_eq!((ids, place), (vec![1, 6], TreePlace::After(8)));
            let [src, tests, readme] = items();
            change.borrow().as_ref().expect("a tree").set_items(ui, [readme, src, tests]);
        });
        shown.replace(Some(tree.clone()));
        let mut windows = two_windows(|| tree.el().h(200.));
        let mut both = |act: &mut dyn FnMut(&mut [Ui; 2]), wanted: &str| {
            act(&mut windows);
            hear(&mut windows);
            assert_eq!([rows(&windows[0]), rows(&windows[1])], [wanted; 2]);
        };
        let press = |ui: &mut Ui, row: usize, modifiers: KeyModifiers| {
            let bounds = nodes(ui)[row].bounds;
            ui.set_modifiers(modifiers);
            click(ui, point(120., bounds.y + bounds.h / 2.));
            ui.set_modifiers(KeyModifiers::default());
        };
        both(&mut |two| press(&mut two[0], 3, KeyModifiers::default()), "src ui main.rs >tests README.md");
        both(&mut |two| press(&mut two[1], 2, COMMAND), "src ui >main.rs >tests README.md");
        // The user closes what holds one of them, and moves both down.
        both(&mut |two| press(&mut two[1], 0, COMMAND), ">src ui >main.rs >tests README.md");
        both(&mut |two| assert!(key(&mut two[1], "left")), ">src >tests README.md");
        let down = Key { name: "down".into(), option: true, ..Default::default() };
        both(&mut |two| assert!(two[1].key(&down)), "README.md >src >tests");
        both(&mut |two| tree.select_items(&mut two[0], [8, 5]), ">README.md src ui >main.rs tests");
    }

    #[test]
    fn a_drag_puts_an_item_before_after_or_into_another() {
        // The rows are src, ui, main.rs, tests, README.md and new.
        for (from, to, part, place) in [
            (4, 1, 0.1, Some(TreePlace::Before(2))),
            (4, 1, 0.5, Some(TreePlace::Into(2))),
            (4, 1, 0.9, Some(TreePlace::After(2))),
            (4, 2, 0.4, Some(TreePlace::Before(5))),
            (4, 0, 0.9, Some(TreePlace::Before(2))),
            (4, 5, 0.5, Some(TreePlace::Into(9))),
            // It is there already.
            (4, 3, 0.9, None),
            (4, 5, 0.1, None),
            // Not into itself or what is under it.
            (0, 0, 0.7, None),
            (0, 1, 0.5, None),
            (0, 2, 0.9, None),
        ] {
            let (_, mut ui, moves) = moving();
            let to = on(&ui, to, part);
            carry(&mut ui, from, to);
            let id = [1, 2, 5, 6, 8, 9][from];
            assert_eq!(*moves.borrow(), Vec::from_iter(place.map(|place| (vec![id], place))), "{from} to {to:?}");
        }
    }

    #[test]
    fn below_the_last_item_of_a_folder_the_pointer_says_how_far_out_an_item_goes() {
        let (_, mut ui, moves) = moving();
        let to = on(&ui, 2, 0.9);
        carry(&mut ui, 5, to);
        let row = nodes(&ui)[2].bounds;
        carry(&mut ui, 5, point(row.x + 4., to.y));
        // Below all rows is the end.
        carry(&mut ui, 1, point(to.x, 195.));
        let new = |place| (vec![9], place);
        assert_eq!(
            *moves.borrow(),
            [new(TreePlace::After(5)), new(TreePlace::After(1)), (vec![2], TreePlace::After(9))]
        );
    }

    #[test]
    fn items_under_a_selected_one_move_with_it_and_the_app_gives_the_tree_its_new_items() {
        let moves: Log<(Vec<usize>, TreePlace)> = Log::default();
        let (log, shown) = (moves.clone(), std::rc::Rc::new(std::cell::RefCell::new(None::<Tree>)));
        let change = shown.clone();
        let tree = Theme::light().tree(items()).on_select_items(|_, _| {}).on_move(move |ui, ids, place| {
            log.borrow_mut().push((ids, place));
            let [src, tests, readme] = items();
            change.borrow().as_ref().unwrap().set_items(ui, [readme, tests.child(src)]);
        });
        *shown.borrow_mut() = Some(tree.clone());
        let mut ui = page(&tree);
        tree.select_items(&mut ui, [1, 2, 3]);
        ui.prepare();
        // The rows are src, ui, button.rs, tree.rs, main.rs, tests and README.md.
        let to = on(&ui, 5, 0.5);
        carry(&mut ui, 0, to);
        assert_eq!(*moves.borrow(), [(vec![1], TreePlace::Into(6))]);
        assert_eq!(rows(&ui), "README.md >tests", "a closed folder shows that they are in it");
        shown.take();
    }

    #[test]
    fn option_with_up_and_down_moves_items_among_those_beside_them() {
        let (tree, mut ui, moves) = moving();
        tree.select(&mut ui, Some(6));
        tab(&mut ui);
        assert!(option(&mut ui, "up") && option(&mut ui, "down"));
        tree.select(&mut ui, Some(5));
        assert!(option(&mut ui, "down") && option(&mut ui, "up"), "it is the last one in its folder");
        tree.select_items(&mut ui, [5, 6]);
        assert!(option(&mut ui, "up"), "they are not beside each other");
        let wanted = [(6, TreePlace::Before(1)), (6, TreePlace::After(8)), (5, TreePlace::Before(2))];
        assert_eq!(*moves.borrow(), wanted.map(|(id, place)| (vec![id], place)));
    }

    #[test]
    fn a_folder_with_nothing_in_it_opens_and_closes_like_another() {
        let opened = Log::default();
        let tree =
            Theme::light().tree([TreeItem::new(1, "new").folder(), TreeItem::new(2, "a")]).on_open(logging(&opened));
        let mut ui = page(&tree);
        tree.select(&mut ui, Some(1));
        tab(&mut ui);
        assert_eq!(nodes(&ui)[0].expanded, Some(false));
        key(&mut ui, "right");
        key(&mut ui, "right");
        assert_eq!((nodes(&ui)[0].expanded, tree.selected()), (Some(true), Some(1)), "nothing is in it to go to");
        key(&mut ui, "enter");
        assert_eq!((nodes(&ui)[0].expanded, opened.borrow().len()), (Some(false), 0));
    }

    #[test]
    fn an_icon_stands_between_the_arrow_and_the_label() {
        let icon = an_icon();
        let tree = Theme::light().tree([TreeItem::new(1, "with").icon(icon), TreeItem::new(2, "without")]);
        let mut ui = page(&tree);
        let label = |ui: &Ui, row: usize| {
            let row = nodes(ui)[row].id;
            ui.bounds(*ui.children(row).last().unwrap()).unwrap().x - ui.bounds(row).unwrap().x
        };
        assert_eq!((label(&ui, 0), label(&ui, 1)), (28. + 26., 28.));
        // The rows show other items now.
        tree.set_items(&mut ui, [TreeItem::new(2, "without"), TreeItem::new(1, "with").icon(icon)]);
        ui.prepare();
        assert_eq!((label(&ui, 0), label(&ui, 1)), (28., 28. + 26.));
        assert_eq!(rows(&ui), "without with");
    }
}
