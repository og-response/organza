//! The command palette: everything an app can do, found by a few letters.

use std::cell::RefCell;
use std::rc::Rc;

use organza::{Color, El, Menu, MenuItem, NodeId, Overlay, Role, Slot, Ui, div, point, text_input};

use crate::Theme;
use crate::find::{Found, Name, ROW};

/// The width of the palette, where the window has the room.
const WIDTH: f32 = 520.;
/// The space above it, as a share of the window.
const ABOVE: f32 = 0.15;
/// The most commands in view.
const MOST: f32 = 10.;

/// Puts the enabled items among `items`, and those of the menus that they open, into `out` with their titles.
fn commands(ui: &Ui, items: Vec<MenuItem>, before: &str, out: &mut Vec<(String, MenuItem)>) {
    for item in items.into_iter().filter(|item| !item.is_separator() && item.is_enabled(ui)) {
        let title = format!("{before}{}", item.title());
        match item.menu() {
            Some(menu) => commands(ui, menu.items.clone(), &format!("{title}: "), out),
            None => out.push((title, item)),
        }
    }
}

impl Theme {
    /// Opens the command palette: a field over a list of the items of `menu`,
    /// which finds those with every word that was typed. An item shows its
    /// shortcut at the right. Down, Up, Page Down and Page Up go through the
    /// list, and Enter or a press closes the palette, gives the focus back and
    /// runs the item. What `MenuItem::enabled_when` says no to is left out. The
    /// items of a submenu are there with its title before theirs, as "Sort by: Name".
    /// Escape and a press outside close it. `hint` stands in the empty field.
    /// Returns the palette, which `Ui::close_overlay` closes from code.
    ///
    /// ```
    /// use organza::{Menu, MenuItem, Ui, div, size, text::FakeText};
    /// use organza_widgets::Theme;
    ///
    /// let mut ui = Ui::new(Box::new(FakeText::default()), size(800., 600.), 1., div().size_full());
    /// let menu = Menu::new("Commands")
    ///     .item(MenuItem::new("Open file", |_| println!("open")).shortcut("cmd-o".parse().unwrap()))
    ///     .item(MenuItem::new("Close window", |_| println!("close")));
    /// Theme::light().open_palette(&mut ui, menu, "Type a command");
    /// ```
    pub fn open_palette(&self, ui: &mut Ui, menu: Menu, hint: &str) -> NodeId {
        let title = menu.title;
        let mut found = Vec::new();
        commands(ui, menu.items, "", &mut found);
        let (titles, items): (Vec<String>, Vec<MenuItem>) = found.into_iter().unzip();
        let names = items
            .iter()
            .zip(titles)
            .map(|(item, title)| {
                let mut name = Name::new(&title);
                name.key = item.key().map(|key| key.label()).unwrap_or_default();
                name.danger = item.is_danger();
                name
            })
            .collect();
        let palette: Rc<RefCell<Option<NodeId>>> = Rc::default();
        let list = Found::new(self, names, None, {
            let palette = palette.clone();
            move |ui, index| {
                if let Some(id) = palette.take() {
                    ui.close_overlay(id);
                    items[index].run(ui);
                }
            }
        });
        let (rows, field) = (Slot::default(), Slot::default());
        let most = MOST * self.row_height(ROW);
        let height = move |list: &Found| list.height().min(most);
        let (typed, keys, shown) = (list.clone(), list.clone(), rows.clone());
        let input: El = text_input("")
            .slot(&field)
            .placeholder(hint)
            .flex_shrink_0()
            .px(14.)
            .py(12.)
            .text_size(self.text_size + 1.)
            .text_color(self.text)
            .selection_color(self.focus.opacity(0.3))
            .on_change(move |ui, field| {
                let query = ui.input_text(field).unwrap_or_default().to_string();
                typed.find(ui, &query);
                if let Some(rows) = shown.get() {
                    let height = height(&typed);
                    ui.set_style(rows, |s| s.size.height = organza::style::Dimension::Length(height));
                }
            })
            .on_key(move |ui, _, key| key.modifiers() == Default::default() && keys.key(ui, key));
        let back = field.clone();
        let panel = div()
            .role(Role::Dialog)
            .access_label(title)
            .flex_col()
            .w_full()
            .max_w(WIDTH)
            .bg(self.surface)
            .border(1.)
            .border_color(self.border)
            .rounded(self.radius + 4.)
            .overflow_hidden()
            .shadow(Color::BLACK.opacity(0.3), point(0., 8.), 24., 0.)
            // The field keeps the focus, whatever is pressed here.
            .on_press(move |ui, _, _| {
                if let Some(field) = back.get().filter(|&field| ui.is_live(field)) {
                    ui.focus(field);
                }
                false
            })
            .on_click(|_, _| {})
            .child(input)
            .child(div().flex_shrink_0().h(1.).bg(self.border))
            .child(list.el().slot(&rows).h(height(&list)));
        let above = ui.viewport().h * ABOVE;
        let backdrop = div()
            .size_full()
            .flex()
            .items_start()
            .justify_center()
            .px(24.)
            .pt(above)
            .on_click(|ui, id| ui.close_overlay(id))
            .child(panel);
        let on_dismiss = Box::new(|ui: &mut Ui, id: NodeId| ui.close_overlay(id));
        let id = ui.open_overlay(backdrop, Overlay { modal: true, on_dismiss: Some(on_dismiss), ..Default::default() });
        *palette.borrow_mut() = Some(id);
        ui.layout();
        if let Some(field) = field.get() {
            ui.focus(field);
        }
        list.reveal(ui);
        id
    }
}

#[cfg(test)]
mod tests {
    use organza::{Menu, MenuItem, Role, Ui, div, point};

    use crate::Theme;
    use crate::test_support::*;

    fn opened(log: &Log<&'static str>) -> Ui {
        let mut ui = ui_with(Theme::light().button("Under"));
        tab(&mut ui);
        let item = |name: &'static str| {
            let log = log.clone();
            MenuItem::new(name, move |_| log.borrow_mut().push(name))
        };
        let menu = Menu::new("Commands")
            .item(item("Open file").shortcut("cmd-o".parse().unwrap()))
            .separator()
            .item(item("Paste").enabled_when(|_| false))
            .item(item("Close window"))
            .item(item("Reopen file"));
        Theme::light().open_palette(&mut ui, menu, "Type a command");
        ui.prepare();
        ui
    }

    fn rows(ui: &Ui) -> Vec<String> {
        ui.access_tree().into_iter().filter(|n| n.role == Role::ListItem).map(|n| n.label).collect()
    }

    #[test]
    fn it_lists_what_can_run_now_with_the_shortcuts() {
        let ui = opened(&Log::default());
        let rows = rows(&ui);
        assert_eq!(rows.len(), 3, "{rows:?}");
        assert!(rows[0].starts_with("Open file ") && rows[0].len() > "Open file ".len(), "{rows:?}");
        assert!(ui.focused_input().is_some(), "typing goes to the field");
    }

    #[test]
    fn letters_and_enter_run_a_command_with_the_focus_given_back() {
        let log = Log::default();
        let mut ui = opened(&log);
        ui.edit(organza::EditCommand::Insert("file".into()));
        ui.prepare();
        assert_eq!(rows(&ui).len(), 2);
        key(&mut ui, "down");
        key(&mut ui, "enter");
        assert_eq!(log.borrow().as_slice(), ["Reopen file"]);
        assert_eq!((rows(&ui).len(), ui.focused()), (0, Some(widget(&ui))));
        assert!(!ui.wants_frame(), "it rests");
    }

    #[test]
    fn a_press_on_a_row_runs_it_and_one_outside_closes() {
        let log = Log::default();
        let mut ui = opened(&log);
        let row = ui.access_tree().into_iter().find(|n| n.label.starts_with("Close")).unwrap().bounds;
        click(&mut ui, point(row.x + 20., row.y + 10.));
        assert_eq!(log.borrow().as_slice(), ["Close window"]);
        let mut ui = opened(&log);
        click(&mut ui, point(5., 295.));
        assert!(rows(&ui).is_empty());
        let mut ui = opened(&log);
        key(&mut ui, "escape");
        assert!(rows(&ui).is_empty());
        assert_eq!(log.borrow().len(), 1);
    }

    #[test]
    fn the_items_of_a_submenu_are_there_with_its_title_before_theirs() {
        let log = Log::default();
        let item = |name: &'static str| {
            let log = log.clone();
            MenuItem::new(name, move |_| log.borrow_mut().push(name))
        };
        let export = Menu::new("Export").item(item("PDF")).submenu(Menu::new("Picture").item(item("PNG")));
        let sort = MenuItem::submenu(Menu::new("Sort").item(item("Name"))).enabled_when(|_| false);
        let mut ui = ui_with(div());
        Theme::light().open_palette(&mut ui, Menu::default().item(item("Save")).submenu(export).item(sort), "");
        ui.prepare();
        assert_eq!(rows(&ui), ["Save", "Export: PDF", "Export: Picture: PNG"]);
        ui.edit(organza::EditCommand::Insert("export png".into()));
        ui.prepare();
        key(&mut ui, "enter");
        assert_eq!(log.borrow().as_slice(), ["PNG"]);
    }

    #[test]
    fn a_menu_with_nothing_in_it_opens_an_empty_list() {
        let mut ui = ui_with(div());
        Theme::dark().open_palette(&mut ui, Menu::new(""), "");
        ui.prepare();
        key(&mut ui, "down");
        key(&mut ui, "enter");
        assert!(rows(&ui).is_empty());
    }
}
