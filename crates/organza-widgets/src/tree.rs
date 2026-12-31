//! Trees: rows that open and close what is under them, such as folders.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use organza::{Canvas, El, Key, Lasting, Local, Slot, Ui, canvas, div};

use crate::Theme;
use crate::callback::Callback;
use crate::kept::{Handle, Kept, OnPage};
use crate::rows::{self, Listed, Listing, Rows};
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
    open: bool,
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

    /// Shows what is under the item from the start.
    pub fn open(self) -> TreeItem {
        TreeItem { open: true, ..self }
    }
}

/// An item in the order of the tree, open or not.
struct Item {
    id: usize,
    label: String,
    depth: usize,
    open: Cell<bool>,
    /// Where the items under it end: they are the ones from the next to this.
    end: usize,
}

/// Puts `items` and all under them into `out`, in the order of the tree.
fn flatten(items: Vec<TreeItem>, depth: usize, out: &mut Vec<Item>) {
    for item in items {
        let at = out.len();
        out.push(Item { id: item.id, label: item.label, depth, open: Cell::new(item.open), end: 0 });
        flatten(item.children, depth + 1, out);
        out[at].end = out.len();
    }
}

/// What the app gave to a tree, and what the user did with it. It outlives the nodes, which are made anew for each page
/// that the tree comes to.
struct Source {
    theme: Given<Theme>,
    items: RefCell<Vec<Item>>,
    /// The items that no closed one hides.
    shown: RefCell<Vec<usize>>,
    listing: Rc<Listing>,
    on_select: RefCell<Option<Callback<usize>>>,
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

    /// Calls `f` with the id of the item that the user opens, by a double press or with Enter, when nothing is under it.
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
        theme.thumbed(&state.rows.view, view).local(&shared).min_w_0().min_h_0().disabled_opacity(DISABLED)
    }

    /// Shows other items. An item that was there before, by its id, stays open or closed, and selected.
    pub fn set_items(&self, ui: &mut Ui, items: impl IntoIterator<Item = TreeItem>) {
        let mut flat = Vec::new();
        flatten(items.into_iter().collect(), 0, &mut flat);
        let at = self.0.get().take(flat);
        self.page(ui).show(ui, at);
    }

    /// The id of the selected item.
    pub fn selected(&self) -> Option<usize> {
        let at = self.0.get().at()?;
        Some(self.0.get().items.borrow()[at].id)
    }

    /// Selects the item `id`, opens those that hold it and scrolls it into
    /// view, or selects none. It does not call `on_select`.
    pub fn select(&self, ui: &mut Ui, id: Option<usize>) {
        let at = id.and_then(|id| self.0.get().find(id));
        if let Some(at) = at {
            let items = self.0.get().items.borrow();
            items[..at].iter().filter(|item| item.end > at).for_each(|holder| holder.open.set(true));
        }
        let page = self.page(ui);
        page.show(ui, at);
        rows::choose(&page, ui, page.rows.at());
    }

    /// The nodes that show it, or some that are on no page.
    fn page(&self, ui: &Ui) -> Rc<State> {
        self.0.page(ui, State::new)
    }
}

impl Source {
    /// Holds `items` from now on, open or closed as they were before. Returns the place of the one that is selected.
    fn take(&self, items: Vec<Item>) -> Option<usize> {
        let selected = self.at().map(|at| self.items.borrow()[at].id);
        let old = self.items.replace(items);
        let was: std::collections::HashMap<usize, bool> = old.iter().map(|item| (item.id, item.open.get())).collect();
        for item in &*self.items.borrow() {
            if let Some(&open) = was.get(&item.id) {
                item.open.set(open);
            }
        }
        selected.and_then(|id| self.find(id))
    }

    /// Finds which items show, and returns the row of the item at `selected`, or of the closed one that hides it.
    fn find_shown(&self, selected: Option<usize>) -> Option<usize> {
        let shown = shown(&self.items.borrow());
        let row = selected.map(|at| shown.partition_point(|&item| item <= at).saturating_sub(1));
        self.shown.replace(shown);
        row
    }

    /// The place of the selected item among all.
    fn at(&self) -> Option<usize> {
        self.shown.borrow().get(self.listing.at()?).copied()
    }

    fn find(&self, id: usize) -> Option<usize> {
        self.items.borrow().iter().position(|item| item.id == id)
    }

    /// Whether something is under the item, and whether it is open.
    fn folder(&self, at: usize) -> (bool, bool) {
        let items = self.items.borrow();
        (items[at].end > at + 1, items[at].open.get())
    }
}

impl State {
    fn new(source: Rc<Kept<Source, State>>) -> State {
        State { rows: Rows::new(&source.theme.get(), ROW, INSET, source.listing.clone()), source }
    }

    /// Finds the rows again, with the item at `selected` selected. One that a closed item hides gives way to that.
    fn show(self: &Rc<Self>, ui: &mut Ui, selected: Option<usize>) {
        let row = self.source.find_shown(selected);
        let count = self.source.shown.borrow().len();
        rows::reset(self, ui, count, row);
    }

    fn turn(self: &Rc<Self>, ui: &mut Ui, at: usize, open: bool) {
        self.source.items.borrow()[at].open.set(open);
        self.show(ui, self.source.at());
    }

    fn select(self: &Rc<Self>, ui: &mut Ui, row: usize) {
        if !rows::choose(self, ui, Some(row)) {
            return;
        }
        if let (Some(at), Some(on_select)) = (self.source.at(), &*self.source.on_select.borrow()) {
            let id = self.source.items.borrow()[at].id;
            on_select.call(ui, id);
        }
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
        if let Some(to) = self.rows.step(key) {
            self.select(ui, to);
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
            "right" if folder => self.select(ui, row + 1),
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
        self.source.fits(&next.source)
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
        Callback::go_on_any(&this.on_open, &new.on_open);
        let at = this.take(new.items.take());
        this.theme.take(&new.theme);
        self.show(ui, at);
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
        let parts = Parts { row: Slot::default(), arrow: Slot::default(), label: Slot::default() };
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
        let folder = item.end > shown[row] + 1;
        let start = START + item.depth as f32 * INDENT;
        ui.set_style(node, |s| s.padding.left = organza::style::LengthPercentage::Length(start));
        ui.set_text(label, &item.label);
        ui.set_paint(arrow, |p| {
            p.opacity = if folder { 1. } else { 0. };
            p.transform.rotate = if item.open.get() { 0. } else { CLOSED };
        });
        ui.set_access(node, |a| a.expanded = folder.then_some(item.open.get()));
    }

    fn press(self: &Rc<Self>, ui: &mut Ui, row: usize, count: u32) {
        self.select(ui, row);
        let Some(at) = self.source.at() else { return };
        let pointed = {
            let depth = self.source.items.borrow()[at].depth as f32;
            let left = self.rows.view.get().and_then(|view| ui.bounds(view)).map_or(0., |view| view.x);
            let x = ui.pointer().map_or(0., |p| p.x) - left - INSET - START - depth * INDENT;
            (0. ..ARROW).contains(&x)
        };
        // The arrow turns at once, and the rest of the row at a double press.
        if (pointed && self.source.folder(at).0) || count == 2 {
            self.open(ui, at);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use organza::{AccessNode, Role, Ui, View, div, point};

    use super::{Tree, TreeItem};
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
}
