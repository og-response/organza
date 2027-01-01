//! Menus that open over the page: a [`Menu`] at a point of the window or under
//! a button, and the buttons that open one.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use organza::style::LengthPercentageAuto;
use organza::{
    AccessValue, Anchor, AnchorAlign, Canvas, Color, Corners, El, Handler, Key, Menu, MenuItem, NodeId, Overlay, Point,
    Role, Ui, canvas, div, point, text,
};

use crate::Theme;
use crate::select::chevron;
use crate::theme::DISABLED;
use crate::toggle::check_mark;

/// The least width of a menu, so that its keys stand clear of short titles.
const MIN_WIDTH: f32 = 200.;
/// The most width of a menu. A longer title is cut.
const MAX_WIDTH: f32 = 360.;
/// The height of an item.
const ROW: f32 = 30.;
/// The space between the items and the menu's edge.
const PADDING: f32 = 5.;
/// The least space between a menu and the window's edges.
const MARGIN: f32 = 8.;
/// The least space between a title and its key.
const KEY_GAP: f32 = 24.;
/// The space between a button and its menu.
const GAP: f32 = 4.;
/// The size of the arrow on a button with a menu.
const ARROW: [f32; 2] = [10., 6.];
/// The side of a check mark, and the space after it.
const MARK: f32 = 14.;
const MARK_GAP: f32 = 8.;
/// The space between an item and the menu that it opens. That lies over the edge of the item's menu a little.
const BESIDE: f32 = PADDING - 2.;
/// How long the pointer rests on an item before its menu opens, or that of another one closes. On the way to an
/// open menu the pointer crosses other items, and that one has to stay for so long.
const REST: Duration = Duration::from_millis(200);

/// The menu that is open beside another one.
#[derive(Clone, Copy)]
struct Beside {
    /// The item that it belongs to, and its row.
    index: usize,
    row: NodeId,
    node: NodeId,
}

/// An open menu. Its items are its nodes, one for one and in order.
struct Popup {
    theme: Theme,
    menu: Menu,
    /// Which items can be chosen, as they were when the menu opened.
    enabled: Vec<bool>,
    /// Where the pointer was when a key last moved the highlight. A row that the key scrolled under it takes none.
    pointer: Cell<Option<Point>>,
    /// The menu whose item opened this one, its node, and the item.
    from: Option<(Rc<Popup>, NodeId, usize)>,
    /// The menu of one of its items, while that is open.
    beside: Cell<Option<Beside>>,
}

impl Popup {
    /// Closes this menu, whose node is `node`, with all that it belongs to, and runs `item`.
    fn run(&self, ui: &mut Ui, node: NodeId, item: &MenuItem) {
        let (mut first, mut from) = (node, &self.from);
        while let Some((popup, node, _)) = from {
            (first, from) = (*node, &popup.from);
        }
        // Those beside it go with it.
        ui.close_overlay(first);
        item.run(ui);
    }

    /// What a press on the item, or Enter, does.
    fn take(self: &Rc<Self>, ui: &mut Ui, node: NodeId, index: usize) {
        if self.menu.items[index].menu().is_some() {
            let by_key = ui.used_keyboard();
            self.open(ui, node, index, by_key);
        } else {
            self.run(ui, node, &self.menu.items[index]);
        }
    }

    /// Opens the menu of the item beside it. By a key its first item is highlighted, and the keys go to it.
    fn open(self: &Rc<Self>, ui: &mut Ui, node: NodeId, index: usize, by_key: bool) {
        let Some(menu) = self.menu.items[index].menu() else { return };
        if self.beside.get().is_none_or(|beside| beside.index != index) {
            self.close_beside(ui);
            let Some(&row) = ui.children(node).get(index) else { return };
            let least = MIN_WIDTH.min(ui.viewport().w - 2. * MARGIN);
            // Its first item stands beside this one.
            let el = self.theme.menu_box(ui, menu.clone(), Some((self.clone(), node, index)));
            let el = el.min_w(least).max_w(MAX_WIDTH).translate(0., -(PADDING + 1.));
            let anchor = Anchor { node: row, gap: BESIDE, align: AnchorAlign::Beside, match_width: false };
            // The items of this menu still hear of the pointer, and a press outside closes all from the first one on.
            let overlay = Overlay { modal: false, on_dismiss: None, owner: Some(row), anchor: Some(anchor) };
            let opened = ui.open_overlay(el, overlay);
            self.beside.set(Some(Beside { index, row, node: opened }));
            ui.set_bg(row, self.theme.hover);
            ui.set_access(row, |a| a.expanded = Some(true));
            ui.layout();
        }
        if let Some(beside) = self.beside.get().filter(|_| by_key) {
            ui.focus(beside.node);
            ui.key(&Key { name: "home".into(), ..Default::default() });
        }
    }

    fn close_beside(&self, ui: &mut Ui) {
        if let Some(Beside { row, node, .. }) = self.beside.take() {
            ui.set_bg(row, Color::TRANSPARENT);
            ui.set_access(row, |a| a.expanded = Some(false));
            ui.close_overlay(node);
        }
    }

    /// The pointer rested on the item: its menu opens, and that of another one closes.
    fn rest(self: &Rc<Self>, ui: &mut Ui, node: NodeId, index: usize) {
        let is_highlighted = ui.focused().is_some() && ui.focused() == ui.children(node).get(index).copied();
        if !is_highlighted || self.beside.get().is_some_and(|beside| beside.index == index) {
            return;
        }
        self.close_beside(ui);
        self.open(ui, node, index, false);
    }

    /// The first enabled item that has `key`, of this menu and of those in it.
    fn item_with(&self, ui: &Ui, key: &Key) -> Option<MenuItem> {
        fn find(ui: &Ui, item: &MenuItem, key: &Key) -> Option<MenuItem> {
            match item.menu() {
                Some(menu) => menu.items.iter().filter(|item| item.is_enabled(ui)).find_map(|item| find(ui, item, key)),
                None => item.key().is_some_and(|k| k.is_press_of(key)).then(|| item.clone()),
            }
        }
        let own = self.menu.items.iter().zip(&self.enabled);
        own.filter(|&(_, enabled)| *enabled).find_map(|(item, _)| find(ui, item, key))
    }

    /// Whether a key belongs to an item of any of the open menus: it runs then.
    fn run_key(&self, ui: &mut Ui, node: NodeId, key: &Key) -> bool {
        if let Some(item) = self.item_with(ui, key) {
            self.run(ui, node, &item);
            return true;
        }
        self.from.as_ref().is_some_and(|(popup, node, _)| popup.run_key(ui, *node, key))
    }

    /// Down, Up, Home and End move the highlight over the items that can be
    /// chosen, and stop at the ends. A letter or digit moves it to the next
    /// one that starts with it, round the end. The key of an item runs it.
    /// Right goes into the menu of an item, and Left and Escape back out of it.
    fn key(self: &Rc<Self>, ui: &mut Ui, node: NodeId, key: &Key) -> bool {
        let can = |&i: &usize| self.enabled[i];
        let items = &self.menu.items;
        let rows = ui.children(node);
        let at = ui.focused().and_then(|f| rows.iter().position(|&row| row == f));
        // Enter and Space click the highlighted item, whatever item has them as its key.
        if at.is_some() && key.modifiers() == Default::default() && matches!(key.name.as_str(), "enter" | "space") {
            return false;
        }
        if self.run_key(ui, node, key) {
            return true;
        }
        let is_plain = key.modifiers() == Default::default();
        let to = match key.name.as_str() {
            "right" if is_plain => match at.filter(|&at| items[at].menu().is_some()) {
                Some(at) => {
                    self.open(ui, node, at, true);
                    return true;
                }
                None => return false,
            },
            "left" | "escape" if is_plain => match &self.from {
                Some((popup, node, index)) => {
                    if let Some(&row) = ui.children(*node).get(*index) {
                        popup.pointer.set(ui.pointer());
                        ui.focus_visible(row);
                    }
                    popup.close_beside(ui);
                    return true;
                }
                None => return false,
            },
            "down" => (at.map_or(0, |at| at + 1)..rows.len()).find(can),
            "up" => (0..at.unwrap_or(rows.len())).rev().find(can),
            "home" => (0..rows.len()).find(can),
            "end" => (0..rows.len()).rev().find(can),
            name if name.chars().count() == 1 && is_plain => {
                let after = at.map_or(0, |at| at + 1);
                let starts = |&i: &usize| items[i].title().to_lowercase().starts_with(&name.to_lowercase());
                (after..rows.len()).chain(0..after).filter(can).find(starts)
            }
            _ => return false,
        };
        if let Some(to) = to {
            self.pointer.set(ui.pointer());
            ui.focus_visible(rows[to]);
            if self.beside.get().is_some_and(|beside| beside.index != to) {
                self.close_beside(ui);
            }
        }
        true
    }

    /// The highlight follows the pointer, so that there is one, whichever moves it.
    fn hover(self: &Rc<Self>, ui: &mut Ui, row: NodeId, index: usize, entered: bool) {
        if self.pointer.get().is_some_and(|at| ui.pointer() == Some(at)) {
            return;
        }
        if entered {
            ui.focus_visible(row);
            if self.beside.get().is_some() || self.menu.items[index].menu().is_some() {
                let popup = self.clone();
                if let Some(menu) = ui.parent(row) {
                    ui.after(menu, REST, move |ui, menu| popup.rest(ui, menu, index));
                }
            }
        } else if ui.focused() == Some(row) {
            ui.parent(row).into_iter().for_each(|menu| ui.focus(menu));
        }
    }
}

/// A press outside a menu, or Escape, closes it.
fn closes() -> Handler {
    Box::new(|ui, id| ui.close_overlay(id))
}

impl Theme {
    /// Opens `menu` with its corner at `at`, a point of the window, or as near
    /// as it fits: at the pointer for a context menu, which `El::on_press`
    /// opens, or under a button. It is a list of the titles with their keys at
    /// the right. `MenuItem::danger` is in the danger colour, and what
    /// `MenuItem::enabled_when` says no to is grey and cannot be chosen. An item
    /// that `MenuItem::checked_when` says yes to has a check mark, and one of
    /// `MenuItem::submenu` an arrow.
    ///
    /// The menu of an item opens beside it when the pointer rests on the item,
    /// and by a click, Enter, Space or Right. Left and Escape close that one alone.
    ///
    /// A click, Enter, Space or the item's own key closes the menu, gives the
    /// focus back and runs the item. Down, Up, Home, End and the first letter
    /// move the highlight, which follows the pointer too. Escape, a press
    /// outside and another size of the window close the menu. Returns the menu,
    /// which `Ui::close_overlay` closes from code.
    pub fn open_menu(&self, ui: &mut Ui, at: Point, menu: Menu) -> NodeId {
        let room = ui.viewport();
        let el = self
            .menu_box(ui, menu, None)
            .absolute()
            .min_w(MIN_WIDTH.min(room.w - 2. * MARGIN))
            .max_w(MAX_WIDTH.min(room.w - 2. * MARGIN))
            .max_h(room.h - 2. * MARGIN);
        let node = ui.open_overlay(el, Overlay { modal: true, on_dismiss: Some(closes()), ..Default::default() });
        ui.layout();
        let size = ui.layout_size(node).unwrap_or_default();
        let near = |at: f32, size: f32, room: f32| at.min(room - size - MARGIN).max(MARGIN);
        ui.set_style(node, |style| {
            style.inset.left = LengthPercentageAuto::Length(near(at.x, size.w, room.w));
            style.inset.top = LengthPercentageAuto::Length(near(at.y, size.h, room.h));
        });
        // The menu itself has the focus while no item is highlighted, so that it gets the keys.
        ui.focus(node);
        ui.dismiss_on_resize(node);
        node
    }

    /// Opens `menu` under `owner`, or above it when there is no room below, as
    /// the menu of a button does: for an [`icon_button`](Theme::icon_button)
    /// with three dots, say, from whose `on_click` you call it with the id that
    /// it gets. The menu is at least as wide as `owner`, as far as the window has
    /// room, follows it, also when the window gets another size, and closes with
    /// it. When a key has opened it, the first item that can be chosen is
    /// highlighted. Else it is as [`Theme::open_menu`].
    pub fn open_menu_under(&self, ui: &mut Ui, owner: NodeId, menu: Menu) -> NodeId {
        let width = ui.layout_size(owner).unwrap_or_default().w.max(MIN_WIDTH);
        let el = self.menu_box(ui, menu, None).min_w(width).max_w(width.max(MAX_WIDTH));
        // It would take the width of the owner for the least one.
        let anchor = Anchor { node: owner, gap: GAP, align: AnchorAlign::Start, match_width: false };
        let overlay = Overlay { modal: true, on_dismiss: Some(closes()), owner: Some(owner), anchor: Some(anchor) };
        let by_key = ui.used_keyboard();
        let node = ui.open_overlay(el, overlay);
        ui.layout();
        ui.focus(node);
        if by_key {
            ui.key(&Key { name: "home".into(), ..Default::default() });
        }
        node
    }

    /// A button with `label` and an arrow, which opens `menu` under it: a press,
    /// Enter, Space or Down. The items run what they were made with. For a
    /// choice whose answer the button shows use [`Theme::select`], and for one
    /// that also does the first thing itself [`Theme::split_button`].
    ///
    /// ```
    /// use organza::{Menu, MenuItem};
    /// use organza_widgets::Theme;
    ///
    /// let menu = Menu::default()
    ///     .item(MenuItem::new("Rename", |_| println!("rename")))
    ///     .item(MenuItem::new("Delete", |_| println!("delete")).danger());
    /// let actions = Theme::light().menu_button("Actions", menu);
    /// # let _ = actions;
    /// ```
    pub fn menu_button(&self, label: &str, menu: Menu) -> El {
        let button = self.button(label).gap(8.).child(self.arrow_down(self.muted));
        self.opens(button.access_expanded(false), menu)
    }

    /// Two buttons in one box: the first has `label` and calls `on_click`, and
    /// the arrow beside it opens `menu` with the other ways to do that, such as
    /// "Save" with "Save as" and "Save a copy". Tab stops at both. A screen
    /// reader names the arrow by the title of `menu`, or by `label` when it has none.
    pub fn split_button(&self, label: &str, menu: Menu, on_click: impl FnMut(&mut Ui, NodeId) + 'static) -> El {
        let (round, [fill, hover, pressed]) = (self.round(), self.resting());
        let name = if menu.title.is_empty() { label } else { &menu.title }.to_string();
        let first = self
            .button(label)
            .flex_1()
            .rounded_corners(Corners { tr: 0., br: 0., ..Corners::all(round) })
            .on_click(on_click);
        let arrow = self
            .pressable(fill, hover, pressed, self.edge())
            .flex_shrink_0()
            .h(self.control_height())
            .px(8.)
            .rounded_corners(Corners { tl: 0., bl: 0., ..Corners::all(round) })
            .access_label(name)
            .access_expanded(false)
            // The edge between the two is drawn once.
            .style(|s| s.margin.left = LengthPercentageAuto::Length(-1.))
            .child(self.arrow_down(self.muted));
        div().flex_row().flex_shrink_0().disabled_opacity(DISABLED).child(first).child(self.opens(arrow, menu))
    }

    /// Makes `button` open `menu` under it.
    fn opens(&self, button: El, menu: Menu) -> El {
        let (theme, menu) = (self.clone(), Rc::new(menu));
        let open = move |ui: &mut Ui, button: NodeId| _ = theme.open_menu_under(ui, button, (*menu).clone());
        let down = open.clone();
        button.on_click(open).on_key(move |ui, button, key| {
            let is_down = key.name == "down" && key.modifiers() == Default::default();
            if is_down {
                down(ui, button);
            }
            is_down
        })
    }

    /// The arrow of a button that opens something under it.
    pub(crate) fn arrow_down(&self, ink: Color) -> El {
        let [w, h] = ARROW;
        canvas(move |c: &mut Canvas| chevron(c, ink)).flex_shrink_0().w(w).h(h)
    }

    /// The box of `menu` with its items, for an overlay. `from` is the item that opens it, if one of another menu does.
    fn menu_box(&self, ui: &Ui, menu: Menu, from: Option<(Rc<Popup>, NodeId, usize)>) -> El {
        let enabled = menu.items.iter().map(|item| !item.is_separator() && item.is_enabled(ui)).collect();
        let checked: Vec<Option<bool>> = menu.items.iter().map(|item| item.is_checked(ui)).collect();
        let theme = self.clone();
        let popup = Rc::new(Popup { theme, menu, enabled, pointer: Cell::new(None), from, beside: Cell::new(None) });
        // The titles stand under each other, whether or not their item can have a mark.
        let marks = checked.iter().any(Option::is_some);
        let row = |(i, &checked): (usize, &Option<bool>)| self.menu_row(&popup, i, marks.then_some(checked));
        let rows: Vec<El> = checked.iter().enumerate().map(row).collect();
        let keys = popup.clone();
        div()
            .role(Role::Menu)
            .access_label(&popup.menu.title)
            .overflow_y_scroll()
            .flex_col()
            .p(PADDING)
            .bg(self.surface)
            .border(1.)
            .border_color(self.border)
            .rounded(self.radius + PADDING)
            .shadow(Color::BLACK.opacity(0.2), point(0., 4.), 16., 0.)
            .focusable()
            .on_key(move |ui, node, key| keys.key(ui, node, key))
            .children(rows)
    }

    /// The row of an item. `mark` is there when the menu has room for check marks, and says whether the item is on
    /// when it can be.
    fn menu_row(&self, popup: &Rc<Popup>, index: usize, mark: Option<Option<bool>>) -> El {
        let item = &popup.menu.items[index];
        if item.is_separator() {
            return div().flex_shrink_0().px(10.).py(PADDING).child(div().h(1.).bg(self.border));
        }
        let enabled = popup.enabled[index];
        let ink = match (enabled, item.is_danger()) {
            (false, _) => self.muted.opacity(0.6),
            (true, true) => self.danger,
            (true, false) => self.text,
        };
        let mut title = text(item.title()).truncate().flex_1().text_color(ink);
        if let Some(on) = mark {
            let mark = canvas(move |c: &mut Canvas| check_mark(c, ink)).size(MARK).flex_shrink_0();
            let mark = mark.when(on != Some(true), |mark| mark.opacity(0.));
            title = div().flex_row().flex_1().min_w_0().items_center().gap(MARK_GAP).child(mark).child(title);
        }
        let row = div()
            .role(Role::MenuItem)
            .access_label(item.title())
            .flex_row()
            .flex_shrink_0()
            .items_center()
            .gap(KEY_GAP)
            .h(self.row_height(ROW))
            .px(10.)
            .rounded(self.radius)
            .text_size(self.text_size)
            .when(mark.flatten().is_some(), |row| row.access_value(AccessValue::Toggled(mark == Some(Some(true)))))
            .child(title)
            .children(item.key().map(|key| self.menu_key(key, enabled)))
            .when(item.menu().is_some(), |row| {
                let ink = if enabled { self.muted } else { ink };
                row.access_expanded(false).child(self.arrow_down(ink).rotate(-90.))
            });
        if !enabled {
            return row.access_disabled();
        }
        let (click, hover) = (popup.clone(), popup.clone());
        row.focusable()
            .focus_bg(self.hover)
            .active_bg(self.pressed)
            .on_hover(move |ui, row, entered| hover.hover(ui, row, index, entered))
            .on_click(move |ui, row| {
                if let Some(node) = ui.parent(row) {
                    click.take(ui, node, index);
                }
            })
    }

    fn menu_key(&self, key: &Key, enabled: bool) -> El {
        let ink = if enabled { self.muted } else { self.muted.opacity(0.6) };
        text(key.label()).whitespace_nowrap().flex_shrink_0().text_color(ink)
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use organza::{AccessValue, Event, Key, Menu, MenuItem, NodeId, Point, Role, Slot, Ui, div, point};

    use super::REST;
    use crate::Theme;
    use crate::test_support::*;

    type Log = Rc<RefCell<Vec<&'static str>>>;

    /// A page with a focused node and a menu open at `at`: Open, Copy, a line, Rename, which is disabled, and Delete.
    struct Opened {
        ui: Ui,
        page: NodeId,
        menu: NodeId,
        ran: Log,
    }

    fn open_at(at: Point) -> Opened {
        let slot = Slot::default();
        let mut ui = ui_with(div().size_full().focusable().slot(&slot));
        let page = slot.get().unwrap();
        ui.focus(page);
        let ran = Log::default();
        let item = |title: &'static str| {
            let ran = ran.clone();
            MenuItem::new(title, move |_: &mut Ui| ran.borrow_mut().push(title))
        };
        let copy = Key { name: "c".into(), command: true, ..Default::default() };
        let menu = Menu::new("File")
            .item(item("Open"))
            .item(item("Copy").shortcut(copy))
            .separator()
            .item(item("Rename").enabled_when(|_| false))
            .item(item("Delete").danger());
        let menu = Theme::light().open_menu(&mut ui, at, menu);
        ui.prepare();
        Opened { ui, page, menu, ran }
    }

    impl Opened {
        fn row(&self, index: usize) -> NodeId {
            child(&self.ui, self.menu, index)
        }

        /// The index of the highlighted item.
        fn highlighted(&self) -> Option<usize> {
            let rows = self.ui.children(self.menu);
            self.ui.focused().and_then(|f| rows.iter().position(|&row| row == f))
        }

        /// How far down in the menu each highlight is drawn.
        fn drawn(&self) -> Vec<f32> {
            let hover = Theme::light().hover.pack_premul();
            let layers = (0..self.ui.layer_slots() as u32).filter(|&l| self.ui.layer_live(l));
            let boxes = layers.flat_map(|l| self.ui.layer_instances(l).0.iter()).filter(|i| i.color == hover);
            boxes.map(|i| i.rect[1]).collect()
        }

        fn top_of(&self, index: usize) -> f32 {
            self.ui.bounds(self.row(index)).unwrap().y - self.ui.bounds(self.menu).unwrap().y
        }

        fn keys(&mut self, names: &[&str]) -> Vec<Option<usize>> {
            names
                .iter()
                .map(|name| {
                    assert!(key(&mut self.ui, name), "{name} is used");
                    self.highlighted()
                })
                .collect()
        }
    }

    #[test]
    fn a_menu_opens_at_the_point_and_stays_in_the_window() {
        let o = open_at(point(20., 30.));
        let b = o.ui.bounds(o.menu).unwrap();
        assert_eq!((b.x, b.y), (20., 30.));
        let o = open_at(point(390., 295.));
        let b = o.ui.bounds(o.menu).unwrap();
        assert_eq!((b.right(), b.bottom()), (392., 292.));
    }

    #[test]
    fn a_menu_higher_than_the_window_scrolls_in_it() {
        let mut ui = ui_with(div().size_full());
        let menu = (0..40).fold(Menu::new("Long"), |m, i| m.item(MenuItem::new(format!("Item {i}"), |_: &mut Ui| {})));
        let menu = Theme::light().open_menu(&mut ui, point(50., 50.), menu);
        ui.prepare();
        let b = ui.bounds(menu).unwrap();
        assert_eq!((b.y, b.h), (8., 284.));
        key(&mut ui, "end");
        let last = ui.bounds(child(&ui, menu, 39)).unwrap();
        assert!(last.bottom() <= b.bottom(), "the last item is in view: {last:?} in {b:?}");
    }

    #[test]
    fn a_click_closes_the_menu_gives_the_focus_back_and_then_runs_the_item() {
        let mut o = open_at(point(20., 30.));
        let copy = o.row(1);
        click_on(&mut o.ui, copy);
        assert!(!o.ui.is_live(o.menu));
        assert_eq!(o.ui.focused(), Some(o.page));
        assert_eq!(*o.ran.borrow(), ["Copy"]);
    }

    #[test]
    fn an_item_may_open_the_next_menu() {
        let mut ui = ui_with(div().size_full());
        let more = MenuItem::new("More", |ui: &mut Ui| {
            let next = Menu::new("Next").item(MenuItem::new("Last", |_: &mut Ui| {}));
            Theme::light().open_menu(ui, point(10., 10.), next);
        });
        let menu = Theme::light().open_menu(&mut ui, point(10., 10.), Menu::new("First").item(more));
        ui.prepare();
        let row = child(&ui, menu, 0);
        click_on(&mut ui, row);
        assert!(!ui.is_live(menu));
        assert_eq!(ui.overlays().len(), 1);
    }

    #[test]
    fn the_arrows_pass_over_lines_and_disabled_items_and_stop_at_the_ends() {
        let mut o = open_at(point(20., 30.));
        assert_eq!(o.highlighted(), None, "nothing is chosen for the user");
        assert_eq!(o.keys(&["down", "down", "down", "down"]), [Some(0), Some(1), Some(4), Some(4)]);
        assert_eq!(o.keys(&["up", "home", "up", "end"]), [Some(1), Some(0), Some(0), Some(4)]);
        key(&mut o.ui, "enter");
        assert_eq!(*o.ran.borrow(), ["Delete"]);
        let mut o = open_at(point(20., 30.));
        assert_eq!(o.keys(&["up"]), [Some(4)]);
    }

    #[test]
    fn a_letter_finds_the_next_item_that_starts_with_it() {
        let mut o = open_at(point(20., 30.));
        assert_eq!(o.keys(&["d", "o", "r", "c"]), [Some(4), Some(0), Some(0), Some(1)], "Rename cannot be chosen");
    }

    #[test]
    fn the_key_of_an_item_runs_it() {
        let mut o = open_at(point(20., 30.));
        o.ui.key(&Key { name: "C".into(), command: true, ..Default::default() });
        assert!(!o.ui.is_live(o.menu));
        assert_eq!(*o.ran.borrow(), ["Copy"]);
    }

    #[test]
    fn there_is_one_highlight_and_the_pointer_and_the_keys_both_move_it() {
        let mut o = open_at(point(20., 30.));
        let at = centre(&o.ui, o.row(1));
        move_to(&mut o.ui, at);
        assert_eq!(o.highlighted(), Some(1));
        assert_eq!(o.drawn(), [o.top_of(1)]);
        assert_eq!(o.keys(&["up"]), [Some(0)]);
        assert_eq!(o.drawn(), [o.top_of(0)]);
        let at = centre(&o.ui, o.row(3));
        move_to(&mut o.ui, at);
        assert_eq!(o.highlighted(), Some(0), "a disabled item takes no highlight");
        let at = centre(&o.ui, o.row(4));
        move_to(&mut o.ui, at);
        assert_eq!(o.highlighted(), Some(4));
        move_to(&mut o.ui, point(1., 1.));
        assert_eq!((o.highlighted(), o.drawn()), (None, vec![]));
        assert_eq!(o.keys(&["down"]), [Some(0)], "the keys still work");
    }

    #[test]
    fn the_highlight_goes_with_the_pointer_from_row_to_row() {
        let mut o = open_at(point(20., 30.));
        let mut seen = Vec::new();
        for index in [0, 1, 0, 1] {
            let at = centre(&o.ui, o.row(index));
            move_to(&mut o.ui, at);
            seen.push(o.highlighted());
        }
        assert_eq!(seen, [Some(0), Some(1), Some(0), Some(1)]);
    }

    #[test]
    fn a_row_that_the_keys_scroll_under_a_still_pointer_takes_no_highlight() {
        let mut ui = ui_with(div().size_full());
        let menu = (0..40).fold(Menu::new("Long"), |m, i| m.item(MenuItem::new(format!("Item {i}"), |_: &mut Ui| {})));
        let menu = Theme::light().open_menu(&mut ui, point(50., 8.), menu);
        ui.prepare();
        let highlighted = |ui: &Ui| ui.children(menu).iter().position(|&row| ui.focused() == Some(row));
        let at = centre(&ui, child(&ui, menu, 4));
        move_to(&mut ui, at);
        for index in 5..25 {
            key(&mut ui, "down");
            ui.prepare();
            assert_eq!(highlighted(&ui), Some(index));
        }
        let first = ui.children(menu).iter().position(|&row| ui.bounds(row).unwrap().contains(at)).unwrap();
        assert!(first > 4, "the menu has scrolled");
        move_to(&mut ui, point(at.x, at.y + super::ROW));
        assert_eq!(highlighted(&ui), Some(first + 1), "the pointer moves it again");
    }

    #[test]
    fn enter_runs_the_highlighted_item_and_not_the_one_whose_key_it_is() {
        let ran = Log::default();
        let item = |title: &'static str, key: &str| {
            let ran = ran.clone();
            MenuItem::new(title, move |_: &mut Ui| ran.borrow_mut().push(title))
                .shortcut(Key { name: key.into(), ..Default::default() })
        };
        for name in ["enter", "space"] {
            for keys in [vec![name], vec!["down", name]] {
                let mut ui = ui_with(div().size_full());
                let menu = Menu::new("File").item(item("Open", "f1")).item(item("Rename", name));
                Theme::light().open_menu(&mut ui, point(20., 30.), menu);
                ui.prepare();
                keys.iter().for_each(|name| assert!(key(&mut ui, name)));
            }
        }
        assert_eq!(*ran.borrow(), ["Rename", "Open", "Rename", "Open"]);
    }

    #[test]
    fn a_disabled_item_and_a_line_do_nothing_when_they_are_pressed() {
        let mut o = open_at(point(20., 30.));
        for index in [2, 3] {
            let row = o.row(index);
            click_on(&mut o.ui, row);
        }
        assert!(o.ui.is_live(o.menu) && o.ran.borrow().is_empty());
    }

    #[test]
    fn another_size_of_the_window_closes_it_and_gives_the_focus_back() {
        let mut o = open_at(point(20., 20.));
        o.ui.set_viewport(organza::size(500., 300.), 1.);
        assert!(!o.ui.is_live(o.menu));
        assert_eq!(o.ui.focused(), Some(o.page));
    }

    #[test]
    fn a_press_outside_and_escape_close_it_and_run_nothing() {
        let mut o = open_at(point(20., 30.));
        press(&mut o.ui, point(380., 10.));
        assert!(!o.ui.is_live(o.menu));
        let mut o = open_at(point(20., 30.));
        o.ui.dispatch(Event::ButtonDown { pos: point(380., 10.), button: organza::PointerButton::Secondary });
        assert!(!o.ui.is_live(o.menu));
        let mut o = open_at(point(20., 30.));
        key(&mut o.ui, "escape");
        assert!(!o.ui.is_live(o.menu) && o.ran.borrow().is_empty());
        assert_eq!(o.ui.focused(), Some(o.page));
    }

    #[test]
    fn a_screen_reader_reads_the_titles_and_which_can_be_chosen() {
        let o = open_at(point(20., 30.));
        let items: Vec<_> = o.ui.access_tree().into_iter().map(|n| (n.role, n.label, n.disabled)).collect();
        let item = |label: &str, disabled| (Role::MenuItem, label.to_string(), disabled);
        let all = [item("Open", false), item("Copy", false), item("Rename", true), item("Delete", false)];
        assert_eq!(items[0], (Role::Menu, "File".into(), false));
        assert_eq!(items[1..], all);
    }

    /// A page with a button at `top` that has a menu of three items, and what they ran.
    fn with_button(top: f32) -> (Ui, NodeId, Log) {
        let ran = Log::default();
        let item = |title: &'static str| {
            let ran = ran.clone();
            MenuItem::new(title, move |_: &mut Ui| ran.borrow_mut().push(title))
        };
        let menu = Menu::default().item(item("Cut").enabled_when(|_| false)).item(item("Copy")).item(item("Paste"));
        let button = Slot::default();
        let ui = ui_with(
            div().pt(top).flex_col().items_start().child(Theme::light().menu_button("Edit", menu).slot(&button)),
        );
        (ui, button.get().expect("mounted"), ran)
    }

    #[test]
    fn a_press_on_a_menu_button_opens_the_menu_under_it_with_nothing_highlighted() {
        let (mut ui, button, ran) = with_button(0.);
        for _ in 0..2 {
            click_on(&mut ui, button);
            let menu = ui.overlays()[0];
            let (under, over) = (ui.bounds(menu).expect("laid out"), ui.bounds(button).expect("laid out"));
            assert_eq!(under.y, over.y + over.h + super::GAP);
            assert_eq!(under.w, super::MIN_WIDTH, "as wide as another menu");
            assert_eq!(ui.focused(), Some(menu));
            let copy = child(&ui, menu, 1);
            click_on(&mut ui, copy);
            assert!(ui.overlays().is_empty());
        }
        assert_eq!(*ran.borrow(), ["Copy", "Copy"], "it opens again and again");
    }

    #[test]
    fn a_key_opens_it_at_the_first_item_that_can_be_chosen_and_gives_the_focus_back() {
        let (mut ui, button, ran) = with_button(0.);
        tab(&mut ui);
        for name in ["down", "enter", "space"] {
            assert!(key(&mut ui, name));
            let menu = ui.overlays()[0];
            assert_eq!(ui.focused(), Some(child(&ui, menu, 1)), "{name}");
            key(&mut ui, "enter");
            assert_eq!(ui.focused(), Some(button));
        }
        assert_eq!(*ran.borrow(), ["Copy"; 3]);
        key(&mut ui, "down");
        key(&mut ui, "escape");
        assert_eq!((ui.overlays().len(), ui.focused()), (0, Some(button)));
    }

    #[test]
    fn without_room_below_the_menu_is_above_the_button_and_it_goes_with_the_button() {
        let (mut ui, button, _) = with_button(250.);
        click_on(&mut ui, button);
        let menu = ui.bounds(ui.overlays()[0]).expect("laid out");
        assert!(menu.y + menu.h <= ui.bounds(button).expect("laid out").y);
        ui.remove(button);
        assert!(ui.overlays().is_empty());
    }

    #[test]
    fn a_menu_under_a_button_as_wide_as_the_window_stays_in_it_also_in_one_of_another_size() {
        let menu = Menu::default().item(MenuItem::new("Copy", |_| {}));
        let mut ui = ui_with(div().flex_col().child(Theme::light().menu_button("Edit", menu)));
        let button = child(&ui, widget(&ui), 0);
        assert_eq!(ui.layout_size(button).map(|size| size.w), Some(400.));
        click_on(&mut ui, button);
        // The second is the first after the keyboard of a phone has gone, the third a phone that was turned.
        for window in [organza::size(400., 300.), organza::size(400., 600.), organza::size(300., 600.)] {
            ui.set_viewport(window, 1.);
            ui.prepare();
            let bounds = ui.bounds(ui.overlays()[0]).expect("laid out");
            assert_eq!((bounds.x, bounds.w), (super::MARGIN, window.w - 2. * super::MARGIN));
        }
    }

    #[test]
    fn a_split_button_that_is_off_is_dimmed() {
        let theme = Theme::light();
        let split = theme.split_button("Save", Menu::default(), |_, _| {}).disabled(true);
        let ui = ui_with(div().flex_row().child(split));
        let first = child(&ui, child(&ui, widget(&ui), 0), 0);
        assert!(border_is(&ui, first, theme.border.opacity(0.5)));
    }

    #[test]
    fn a_split_button_runs_its_first_half_and_opens_the_menu_with_the_second() {
        let ran = Log::default();
        let (save, copy) = (ran.clone(), ran.clone());
        let menu = Menu::new("More ways to save").item(MenuItem::new("Copy", move |_| copy.borrow_mut().push("Copy")));
        let split = Theme::light().split_button("Save", menu, move |_, _| save.borrow_mut().push("Save"));
        let mut ui = ui_with(div().flex_row().child(split));
        let split = child(&ui, widget(&ui), 0);
        let (first, second) = (child(&ui, split, 0), child(&ui, split, 1));
        click_on(&mut ui, first);
        assert_eq!((ran.borrow().clone(), ui.overlays().len()), (vec!["Save"], 0));
        tab(&mut ui);
        assert_eq!(ui.focused(), Some(second));
        key(&mut ui, "down");
        key(&mut ui, "enter");
        assert_eq!(*ran.borrow(), ["Save", "Copy"]);
        let heard: Vec<_> = ui.access_tree().into_iter().map(|n| (n.role, n.label, n.expanded)).collect();
        let button = |label: &str, opens| (Role::Button, label.to_string(), opens);
        assert_eq!(heard, [button("Save", None), button("More ways to save", Some(false))]);
        let height = |id| ui.layout_size(id).map(|size| size.h);
        assert_eq!(height(first), height(second));
    }

    /// A menu at the left of the window with Open, then Sort, which holds Name, with a check mark, Size, with none,
    /// and More, which holds Kind with Command-K, and then Close.
    fn nested(runs: &Log) -> (Ui, NodeId, NodeId) {
        nested_at(runs, 600., point(10., 10.))
    }

    fn nested_at(runs: &Log, width: f32, at: Point) -> (Ui, NodeId, NodeId) {
        let slot = Slot::default();
        let mut ui = ui_with(div().size_full().focusable().slot(&slot));
        ui.set_viewport(organza::size(width, 300.), 1.);
        let page = slot.get().unwrap();
        ui.focus(page);
        let item = |title: &'static str| {
            let runs = runs.clone();
            MenuItem::new(title, move |_: &mut Ui| runs.borrow_mut().push(title))
        };
        let kind = Key { name: "k".into(), command: true, ..Default::default() };
        let more = Menu::new("More").item(item("Kind").shortcut(kind));
        let sort = Menu::new("Sort")
            .item(item("Name").checked_when(|_| true))
            .item(item("Size").checked_when(|_| false))
            .submenu(more);
        let menu = Menu::new("View").item(item("Open")).submenu(sort).item(item("Close"));
        let menu = Theme::light().open_menu(&mut ui, at, menu);
        ui.prepare();
        (ui, page, menu)
    }

    /// The title of the highlighted item.
    fn highlight(ui: &Ui) -> String {
        let focused = ui.access_tree().into_iter().find(|n| n.focused && n.role == Role::MenuItem);
        focused.map_or(String::new(), |n| n.label)
    }

    /// Goes to the row `index` of `menu` and stays for a second.
    fn rest_on(ui: &mut Ui, menu: NodeId, index: usize) {
        let at = centre(ui, child(ui, menu, index));
        move_to(ui, at);
        settle(ui);
    }

    #[test]
    fn right_goes_into_a_submenu_and_left_and_escape_go_back() {
        let runs = Log::default();
        let (mut ui, _, menu) = nested(&runs);
        for name in ["down", "down", "right"] {
            assert!(key(&mut ui, name), "{name}");
        }
        assert_eq!((highlight(&ui).as_str(), ui.overlays().len()), ("Name", 2));
        assert!(!key(&mut ui, "right"), "Name opens nothing");
        key(&mut ui, "end");
        key(&mut ui, "enter");
        assert_eq!((highlight(&ui).as_str(), ui.overlays().len()), ("Kind", 3));
        key(&mut ui, "left");
        assert_eq!((highlight(&ui).as_str(), ui.overlays().len()), ("More", 2));
        key(&mut ui, "escape");
        assert_eq!((highlight(&ui).as_str(), ui.overlays().as_slice()), ("Sort", &[menu][..]));
        key(&mut ui, "escape");
        assert!(ui.overlays().is_empty() && runs.borrow().is_empty());
    }

    #[test]
    fn an_item_of_a_submenu_closes_all_menus_gives_the_focus_back_and_runs() {
        let runs = Log::default();
        let (mut ui, page, _) = nested(&runs);
        for name in ["s", "right", "m", "right", "enter"] {
            assert!(key(&mut ui, name), "{name}");
        }
        assert!(ui.overlays().is_empty());
        assert_eq!((runs.borrow().as_slice(), ui.focused()), (&["Kind"][..], Some(page)));
        let (mut ui, page, menu) = nested(&runs);
        rest_on(&mut ui, menu, 1);
        let size = child(&ui, ui.overlays()[1], 1);
        click_on(&mut ui, size);
        assert!(ui.overlays().is_empty());
        assert_eq!((runs.borrow().as_slice(), ui.focused()), (&["Kind", "Size"][..], Some(page)));
    }

    #[test]
    fn the_key_of_an_item_runs_it_from_any_of_the_open_menus() {
        let kind = Key { name: "k".into(), command: true, ..Default::default() };
        for way in [&[][..], &["s", "right"], &["s", "right", "m", "right"]] {
            let runs = Log::default();
            let (mut ui, ..) = nested(&runs);
            way.iter().for_each(|name| _ = key(&mut ui, name));
            assert!(ui.key(&kind));
            assert_eq!((runs.borrow().as_slice(), ui.overlays().len()), (&["Kind"][..], 0), "after {way:?}");
        }
    }

    #[test]
    fn a_submenu_opens_beside_its_item_when_the_pointer_rests_there_and_closes_when_it_rests_elsewhere() {
        let (mut ui, _, menu) = nested(&Log::default());
        let sort = child(&ui, menu, 1);
        let from = ui.bounds(menu).map(|menu| point(menu.x, menu.y)).unwrap();
        let shows = move |ui: &Ui| filled_with_from(ui, sort, Theme::light().hover, from);
        let at = centre(&ui, sort);
        move_to(&mut ui, at);
        assert_eq!(ui.overlays().len(), 1, "not at once");
        settle(&mut ui);
        let opened = ui.overlays()[1];
        let (row, name) = (ui.bounds(sort).unwrap(), child(&ui, opened, 0));
        assert_eq!(ui.drawn_bounds(name).unwrap().y, row.y, "its first item stands beside the item");
        assert!(ui.drawn_bounds(opened).unwrap().x >= row.right());
        // On the way there the pointer crosses the item below.
        let close = centre(&ui, child(&ui, menu, 2));
        move_to(&mut ui, close);
        let name = ui.drawn_bounds(name).unwrap();
        move_to(&mut ui, point(name.x + 20., name.y + 10.));
        settle(&mut ui);
        assert_eq!((highlight(&ui).as_str(), ui.overlays().len()), ("Name", 2), "it stays open");
        assert!(shows(&ui), "its item still shows that it is open");
        let open = centre(&ui, child(&ui, menu, 0));
        move_to(&mut ui, open);
        ui.advance_to(std::time::Instant::now() + 9 * REST);
        ui.prepare();
        assert_eq!((highlight(&ui).as_str(), ui.overlays().len()), ("Open", 1));
        assert!(!shows(&ui));
        ui.prepare();
        assert!(!ui.wants_frame(), "it rests");
    }

    #[test]
    fn a_click_opens_a_submenu_at_once_and_a_press_outside_closes_all() {
        let (mut ui, page, menu) = nested(&Log::default());
        let sort = child(&ui, menu, 1);
        click_on(&mut ui, sort);
        assert_eq!(ui.overlays().len(), 2);
        click_on(&mut ui, sort);
        assert_eq!(ui.overlays().len(), 2, "a second click leaves it open");
        press(&mut ui, point(390., 290.));
        assert_eq!((ui.overlays().len(), ui.focused()), (0, Some(page)));
    }

    #[test]
    fn a_submenu_goes_to_the_left_where_the_right_has_no_room() {
        let (mut ui, _, menu) = nested_at(&Log::default(), 400., point(390., 290.));
        rest_on(&mut ui, menu, 1);
        let (first, second) = (ui.bounds(menu).unwrap(), ui.drawn_bounds(ui.overlays()[1]).unwrap());
        // The window is too narrow for two menus side by side, and has more room at the left.
        assert_eq!((first.right(), second.x), (392., 8.));
        assert!(second.y >= 0. && second.bottom() <= 300., "{second:?}");
    }

    #[test]
    fn check_marks_and_submenus_are_told_to_screen_readers() {
        let (mut ui, _, menu) = nested(&Log::default());
        let find = |ui: &Ui, label: &str| ui.access_tree().into_iter().find(|n| n.label == label).unwrap();
        assert_eq!((find(&ui, "Sort").expanded, find(&ui, "Open").expanded), (Some(false), None));
        rest_on(&mut ui, menu, 1);
        assert_eq!(find(&ui, "Sort").expanded, Some(true));
        let value = |label| find(&ui, label).value;
        assert_eq!((value("Name"), value("Size")), (AccessValue::Toggled(true), AccessValue::Toggled(false)));
        assert_eq!(value("More"), AccessValue::None);
    }
}
