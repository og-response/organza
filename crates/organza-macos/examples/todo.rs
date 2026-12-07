//! A to-do list made with organza-widgets. Type an item and press Enter to add
//! it. Tick an item off with its checkbox, delete it with its button, and pick
//! All, Open or Done in the filter. The count shows the open items.
//!
//! `cargo run -p organza-macos --example todo` opens the window.
//! `cargo run -p organza-macos --example todo -- --snapshot OUT.png` writes a
//! picture with three items, one of them done, and opens no window.

// The window is macOS only; elsewhere only the tests use the model.
#![cfg_attr(not(target_os = "macos"), allow(dead_code))]

use std::cell::RefCell;
use std::rc::Rc;

use organza::{El, FONT_SEMIBOLD, NodeId, Slot, Ui, div, text};
use organza_widgets::Theme;

/// Which items the list shows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Filter {
    #[default]
    All,
    Open,
    Done,
}

impl Filter {
    const ALL: [Filter; 3] = [Filter::All, Filter::Open, Filter::Done];

    fn label(self) -> &'static str {
        match self {
            Filter::All => "All",
            Filter::Open => "Open",
            Filter::Done => "Done",
        }
    }

    fn keeps(self, item: &Item) -> bool {
        match self {
            Filter::All => true,
            Filter::Open => !item.done,
            Filter::Done => item.done,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Item {
    id: u32,
    title: String,
    done: bool,
}

/// The data of the list. It knows nothing about widgets.
#[derive(Default)]
struct Todo {
    items: Vec<Item>,
    next_id: u32,
    filter: Filter,
}

impl Todo {
    /// Adds an item with the trimmed `title` and returns its id. A blank title adds nothing.
    fn add(&mut self, title: &str) -> Option<u32> {
        let title = title.trim();
        if title.is_empty() {
            return None;
        }
        self.next_id += 1;
        self.items.push(Item { id: self.next_id, title: title.to_string(), done: false });
        Some(self.next_id)
    }

    fn toggle(&mut self, id: u32) {
        if let Some(item) = self.items.iter_mut().find(|item| item.id == id) {
            item.done = !item.done;
        }
    }

    fn remove(&mut self, id: u32) {
        self.items.retain(|item| item.id != id);
    }

    fn open_count(&self) -> usize {
        self.items.iter().filter(|item| !item.done).count()
    }

    /// The items the filter keeps, in the order they were added.
    fn visible(&self) -> impl Iterator<Item = &Item> {
        let filter = self.filter;
        self.items.iter().filter(move |item| filter.keeps(item))
    }
}

/// The window: the state, the theme, and the nodes the handlers update.
#[derive(Clone)]
struct Page {
    todo: Rc<RefCell<Todo>>,
    theme: Theme,
    input: Slot,
    filter: Slot,
    list: Slot,
    count: Slot,
}

impl Page {
    fn new(theme: Theme) -> Page {
        Page {
            todo: Rc::default(),
            theme,
            input: Slot::default(),
            filter: Slot::default(),
            list: Slot::default(),
            count: Slot::default(),
        }
    }

    /// Builds the window under the root and fills the list.
    fn mount(&self, ui: &mut Ui) {
        let t = &self.theme;
        // The list's scroll track takes 8 px at the right, so the other rows
        // stop 8 px short of the edge. The rows of the list end at the same line.
        let header = div()
            .flex_col()
            .gap(14.)
            .pr(8.)
            .child(text("To do").text_size(t.text_size + 7.).font_weight(FONT_SEMIBOLD).text_color(t.text))
            .child(self.input_field())
            .child(self.filter_row());
        let page = div().size_full().bg(t.background).p(24.).flex_col().gap(14.).child(header).child(self.list_view());
        ui.append(ui.root(), page);
        self.sync(ui);
    }

    fn input_field(&self) -> El {
        let page = self.clone();
        self.theme
            .text_field("")
            .slot(&self.input)
            .placeholder("What needs doing?")
            .w_full()
            .on_submit(move |ui, field| page.add(ui, field))
    }

    fn filter_row(&self) -> El {
        let page = self.clone();
        let choose = move |ui: &mut Ui, index: usize| page.set_filter(ui, Filter::ALL[index]);
        div()
            .flex_row()
            .items_center()
            .justify_between()
            .child(self.theme.select(&Filter::ALL.map(Filter::label), 0, choose).slot(&self.filter))
            .child(text("").text_size(self.theme.text_size).text_color(self.theme.muted).slot(&self.count))
    }

    fn list_view(&self) -> El {
        let rows = div().slot(&self.list).flex_col().gap(6.).w_full();
        self.theme.scroll_area(rows).h(260.)
    }

    /// Makes the list and the count show the state.
    fn sync(&self, ui: &mut Ui) {
        let todo = self.todo.borrow();
        if let Some(list) = self.list.get() {
            ui.clear_children(list);
            for item in todo.visible() {
                ui.append(list, self.row(item));
            }
        }
        if let Some(count) = self.count.get() {
            ui.set_text(count, &format!("{} open", todo.open_count()));
        }
    }

    fn row(&self, item: &Item) -> El {
        let (toggle, delete) = (self.clone(), self.clone());
        let id = item.id;
        div()
            .flex_row()
            .items_center()
            .justify_between()
            .w_full()
            .child(self.theme.checkbox(&item.title, item.done, move |ui, _| toggle.toggle(ui, id)))
            .child(self.theme.button("Delete").on_click(move |ui, _| delete.delete(ui, id)))
    }

    fn add(&self, ui: &mut Ui, field: NodeId) {
        let title = ui.input_text(field).unwrap_or_default().to_string();
        ui.set_input_text(field, "");
        self.todo.borrow_mut().add(&title);
        self.sync(ui);
    }

    fn toggle(&self, ui: &mut Ui, id: u32) {
        self.todo.borrow_mut().toggle(id);
        self.sync(ui);
    }

    fn delete(&self, ui: &mut Ui, id: u32) {
        self.todo.borrow_mut().remove(id);
        self.sync(ui);
    }

    fn set_filter(&self, ui: &mut Ui, filter: Filter) {
        self.todo.borrow_mut().filter = filter;
        self.sync(ui);
    }
}

#[cfg(target_os = "macos")]
fn main() {
    use std::path::PathBuf;

    use organza_macos::WindowOptions;

    let theme = Theme::light();
    let options = WindowOptions {
        title: "To do".into(),
        width: 420.,
        height: 560.,
        clear: theme.background,
        max_fps: None,
        activate: true,
        ..Default::default()
    };
    let args: Vec<String> = std::env::args().collect();
    if let Some(at) = args.iter().position(|arg| arg == "--snapshot") {
        let path = PathBuf::from(args.get(at + 1).expect("usage: todo --snapshot OUT.png"));
        organza_macos::snapshot(&options, 2., 2, &path, move |ui| {
            let page = Page::new(theme);
            page.mount(ui);
            let done = page.todo.borrow_mut().add("Buy milk");
            page.todo.borrow_mut().add("Write the report");
            page.todo.borrow_mut().add("Call Ada");
            if let Some(id) = done {
                page.todo.borrow_mut().toggle(id);
            }
            page.sync(ui);
            Box::new(())
        })
        .expect("write the PNG");
    } else {
        organza_macos::run(options, move |ui| {
            Page::new(theme).mount(ui);
            Box::new(())
        });
    }
}

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(test)]
mod tests {
    use organza::text::FakeText;
    use organza::{EditCommand, Event, Key, NodeId, Ui, point, size};

    use super::*;

    fn window() -> (Ui, Page) {
        let page = Page::new(Theme::light());
        let mut ui = Ui::new(Box::new(FakeText::default()), size(420., 560.), 1., div().size_full());
        page.mount(&mut ui);
        ui.prepare();
        (ui, page)
    }

    fn titles(page: &Page) -> Vec<String> {
        page.todo.borrow().visible().map(|item| item.title.clone()).collect()
    }

    fn rows(ui: &Ui, page: &Page) -> Vec<NodeId> {
        ui.children(page.list.get().expect("mounted"))
    }

    fn click(ui: &mut Ui, id: NodeId) {
        let b = ui.bounds(id).expect("laid out");
        let at = point(b.x + b.w / 2., b.y + b.h / 2.);
        ui.dispatch(Event::MouseDown { pos: at });
        ui.dispatch(Event::MouseUp { pos: at });
        ui.prepare();
    }

    fn press_key(ui: &mut Ui, name: &str) {
        ui.key(&Key { name: name.into(), ..Default::default() });
        ui.prepare();
    }

    fn type_and_enter(ui: &mut Ui, page: &Page, title: &str) {
        ui.focus(page.input.get().expect("mounted"));
        ui.edit(EditCommand::Insert(title.into()));
        ui.edit(EditCommand::Enter);
        ui.prepare();
    }

    #[test]
    fn typing_an_item_and_pressing_enter_adds_it_and_clears_the_field() {
        let (mut ui, page) = window();
        type_and_enter(&mut ui, &page, "  Buy milk  ");
        assert_eq!(titles(&page), ["Buy milk"]);
        assert_eq!(ui.input_text(page.input.get().expect("mounted")), Some(""));
        assert_eq!(rows(&ui, &page).len(), 1);
    }

    #[test]
    fn a_blank_item_is_not_added() {
        let (mut ui, page) = window();
        type_and_enter(&mut ui, &page, "   ");
        assert!(titles(&page).is_empty());
        assert!(rows(&ui, &page).is_empty());
    }

    #[test]
    fn checking_an_item_off_updates_the_count_and_the_item() {
        let (mut ui, page) = window();
        type_and_enter(&mut ui, &page, "Buy milk");
        type_and_enter(&mut ui, &page, "Call Ada");
        let checkbox = ui.children(rows(&ui, &page)[0])[0];
        click(&mut ui, checkbox);
        assert!(page.todo.borrow().items[0].done);
        assert_eq!(ui.text(page.count.get().expect("mounted")), Some("1 open"));
    }

    #[test]
    fn the_filter_shows_only_the_open_items_and_delete_removes_one() {
        let (mut ui, page) = window();
        type_and_enter(&mut ui, &page, "Buy milk");
        type_and_enter(&mut ui, &page, "Call Ada");
        let checkbox = ui.children(rows(&ui, &page)[0])[0];
        click(&mut ui, checkbox);

        ui.focus(page.filter.get().expect("mounted"));
        press_key(&mut ui, "down");
        press_key(&mut ui, "down");
        press_key(&mut ui, "enter");
        assert_eq!(page.todo.borrow().filter, Filter::Open);
        assert_eq!(titles(&page), ["Call Ada"]);

        let delete = ui.children(rows(&ui, &page)[0])[1];
        click(&mut ui, delete);
        assert_eq!(page.todo.borrow().items.iter().map(|i| i.title.as_str()).collect::<Vec<_>>(), ["Buy milk"]);
        assert!(rows(&ui, &page).is_empty());
    }
}
