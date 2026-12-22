//! Context menus: a [`Menu`] that opens at a point of the window.

use std::cell::Cell;
use std::rc::Rc;

use organza::style::LengthPercentageAuto;
use organza::{Color, El, Key, Menu, NodeId, Overlay, Point, Role, Ui, div, point, text};

use crate::Theme;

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

/// An open menu. Its items are its nodes, one for one and in order.
struct Popup {
    menu: Menu,
    /// Which items can be chosen, as they were when the menu opened.
    enabled: Vec<bool>,
    /// Where the pointer was when a key last moved the highlight. A row that the key scrolled under it takes none.
    pointer: Cell<Option<Point>>,
}

impl Popup {
    fn run(&self, ui: &mut Ui, node: NodeId, item: usize) {
        ui.close_overlay(node);
        self.menu.items[item].run(ui);
    }

    /// Down, Up, Home and End move the highlight over the items that can be
    /// chosen, and stop at the ends. A letter or digit moves it to the next
    /// one that starts with it, round the end. The key of an item runs it.
    fn key(&self, ui: &mut Ui, node: NodeId, key: &Key) -> bool {
        let can = |&i: &usize| self.enabled[i];
        let items = &self.menu.items;
        let rows = ui.children(node);
        let at = ui.focused().and_then(|f| rows.iter().position(|&row| row == f));
        // Enter and Space click the highlighted item, whatever item has them as its key.
        if at.is_some() && key.modifiers() == Default::default() && matches!(key.name.as_str(), "enter" | "space") {
            return false;
        }
        if let Some(i) = (0..items.len()).filter(can).find(|&i| items[i].key().is_some_and(|k| k.is_press_of(key))) {
            self.run(ui, node, i);
            return true;
        }
        let to = match key.name.as_str() {
            "down" => (at.map_or(0, |at| at + 1)..rows.len()).find(can),
            "up" => (0..at.unwrap_or(rows.len())).rev().find(can),
            "home" => (0..rows.len()).find(can),
            "end" => (0..rows.len()).rev().find(can),
            name if name.chars().count() == 1 && key.modifiers() == Default::default() => {
                let after = at.map_or(0, |at| at + 1);
                let starts = |&i: &usize| items[i].title().to_lowercase().starts_with(&name.to_lowercase());
                (after..rows.len()).chain(0..after).filter(can).find(starts)
            }
            _ => return false,
        };
        if let Some(to) = to {
            self.pointer.set(ui.pointer());
            ui.focus_visible(rows[to]);
        }
        true
    }

    /// The highlight follows the pointer, so that there is one, whichever moves it.
    fn hover(&self, ui: &mut Ui, row: NodeId, entered: bool) {
        if self.pointer.get().is_some_and(|at| ui.pointer() == Some(at)) {
            return;
        }
        if entered {
            ui.focus_visible(row);
        } else if ui.focused() == Some(row) {
            ui.parent(row).into_iter().for_each(|menu| ui.focus(menu));
        }
    }
}

impl Theme {
    /// Opens `menu` with its corner at `at`, a point of the window, or as near
    /// as it fits: at the pointer for a context menu, which `El::on_press`
    /// opens, or under a button. It is a list of the titles with their keys at
    /// the right. `MenuItem::danger` is in the danger colour, and what
    /// `MenuItem::enabled_when` says no to is grey and cannot be chosen.
    ///
    /// A click, Enter, Space or the item's own key closes the menu, gives the
    /// focus back and runs the item. Down, Up, Home, End and the first letter
    /// move the highlight, which follows the pointer too. Escape, a press
    /// outside and another size of the window close the menu. Returns the menu,
    /// which `Ui::close_overlay` closes from code.
    pub fn open_menu(&self, ui: &mut Ui, at: Point, menu: Menu) -> NodeId {
        let enabled = menu.items.iter().map(|item| !item.is_separator() && item.is_enabled(ui)).collect();
        let popup = Rc::new(Popup { menu, enabled, pointer: Cell::new(None) });
        let rows: Vec<El> = (0..popup.menu.items.len()).map(|i| self.menu_row(&popup, i)).collect();
        let keys = popup.clone();
        let room = ui.viewport();
        let el = div()
            .role(Role::Menu)
            .access_label(&popup.menu.title)
            .absolute()
            .overflow_y_scroll()
            .flex_col()
            .min_w(MIN_WIDTH.min(room.w - 2. * MARGIN))
            .max_w(MAX_WIDTH.min(room.w - 2. * MARGIN))
            .max_h(room.h - 2. * MARGIN)
            .p(PADDING)
            .bg(self.surface)
            .border(1.)
            .border_color(self.border)
            .rounded(self.radius + PADDING)
            .shadow(Color::BLACK.opacity(0.2), point(0., 4.), 16., 0.)
            .focusable()
            .on_key(move |ui, node, key| keys.key(ui, node, key))
            .children(rows);
        let on_dismiss = Box::new(|ui: &mut Ui, id: NodeId| ui.close_overlay(id));
        let node = ui.open_overlay(el, Overlay { modal: true, on_dismiss: Some(on_dismiss), ..Default::default() });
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

    fn menu_row(&self, popup: &Rc<Popup>, index: usize) -> El {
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
        let row = div()
            .role(Role::MenuItem)
            .access_label(item.title())
            .flex_row()
            .flex_shrink_0()
            .items_center()
            .gap(KEY_GAP)
            .h(ROW)
            .px(10.)
            .rounded(self.radius)
            .text_size(self.text_size)
            .child(text(item.title()).truncate().flex_1().text_color(ink))
            .children(item.key().map(|key| self.menu_key(key, enabled)));
        if !enabled {
            return row.access_disabled();
        }
        let (click, hover) = (popup.clone(), popup.clone());
        row.focusable()
            .focus_bg(self.hover)
            .active_bg(self.pressed)
            .on_hover(move |ui, row, entered| hover.hover(ui, row, entered))
            .on_click(move |ui, row| {
                if let Some(node) = ui.parent(row) {
                    click.run(ui, node, index);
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

    use organza::{Event, Key, Menu, MenuItem, NodeId, Point, Role, Slot, Ui, div, point};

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
}
