# Organza recipes

Whole pieces to copy. Each block compiles by itself against the crates `organza`, `organza-desktop`, `organza-widgets` and
`organza-markdown`: `node skills/check.mjs` in the repository builds all of them.

- [A page that follows from its state](#a-page-that-follows-from-its-state)
- [Two panes](#two-panes)
- [An app with a sidebar, a toolbar and a status bar](#an-app-with-a-sidebar-a-toolbar-and-a-status-bar)
- [A window with tabs in its title bar](#a-window-with-tabs-in-its-title-bar)
- [An editor with panels to move](#an-editor-with-panels-to-move)
- [A settings page](#a-settings-page)
- [A form with Reset](#a-form-with-reset)
- [A form that says what is wrong](#a-form-that-says-what-is-wrong)
- [A dialog that asks first](#a-dialog-that-asks-first)
- [A dialog with a field in it](#a-dialog-with-a-field-in-it)
- [A context menu](#a-context-menu)
- [A button with a menu](#a-button-with-a-menu)
- [A list with a search field](#a-list-with-a-search-field)
- [A button that takes something away](#a-button-that-takes-something-away)
- [A list of 100,000 rows](#a-list-of-100000-rows)
- [A table that sorts](#a-table-that-sorts)
- [A tree of folders](#a-tree-of-folders)
- [Slow work in a thread](#slow-work-in-a-thread)
- [A file that loads while the window is open](#a-file-that-loads-while-the-window-is-open)
- [Shortcuts](#shortcuts)
- [A timer](#a-timer)
- [A notice that goes away](#a-notice-that-goes-away)
- [A chart](#a-chart)
- [A drawing of your own](#a-drawing-of-your-own)
- [An icon button](#an-icon-button)
- [A card with people in it, and what to show when there is none](#a-card-with-people-in-it-and-what-to-show-when-there-is-none)
- [Tabs](#tabs)
- [One of a few](#one-of-a-few)
- [Several pages: numbers and steps](#several-pages-numbers-and-steps)
- [A number, a date and one of many](#a-number-a-date-and-one-of-many)
- [A command palette](#a-command-palette)
- [A panel beside a button, or from the edge](#a-panel-beside-a-button-or-from-the-edge)
- [A progress bar](#a-progress-bar)
- [A divider to drag](#a-divider-to-drag)
- [A chat](#a-chat)
- [An answer that streams in](#an-answer-that-streams-in)
- [A test that clicks and types](#a-test-that-clicks-and-types)

## A page that follows from its state

A list with a field, a filter and rows that come and go. `draw` says how the page looks, and nothing else changes it. The
recipes after this one use setters. Their elements go into a `draw` as they are; a `ui.set_…` in a handler becomes a change of
the state.

```rust
use organza::{El, View, div, text};
use organza_widgets::Theme;

struct Todo {
    id: u32,
    what: String,
    done: bool,
}

struct Todos {
    items: Vec<Todo>,
    typed: String,
    only_open: bool,
    theme: Theme,
}

impl Todos {
    fn add(&mut self) {
        let what = std::mem::take(&mut self.typed);
        if !what.trim().is_empty() {
            let id = self.items.iter().map(|item| item.id).max().map_or(0, |id| id + 1);
            self.items.push(Todo { id, what, done: false });
        }
    }
}

fn draw(s: &Todos, view: &View<Todos>) -> El {
    let t = &s.theme;
    let field = t
        .text_field(&s.typed)
        .placeholder("What is there to do?")
        .w_full()
        .on_change(view.on_text(|s: &mut Todos, typed| s.typed = typed.into()))
        .on_submit(view.on_text(|s: &mut Todos, _| s.add()));
    let filter = t.switch(s.only_open, view.on_value(|s: &mut Todos, on| s.only_open = on));
    let filter = div().flex_row().items_center().gap(8.).child(filter).child(text("Only what is open").text_color(t.text));
    let shown: Vec<_> = s.items.iter().filter(|item| !(s.only_open && item.done)).collect();
    let none = shown.is_empty().then(|| t.empty_state("Nothing to do", "Type something above and press Enter."));
    let rows = shown.into_iter().map(|item| {
        let id = item.id;
        let set = view.on_value(move |s: &mut Todos, on| {
            if let Some(item) = s.items.iter_mut().find(|item| item.id == id) {
                item.done = on;
            }
        });
        div().key(id).child(t.checkbox(&item.what, item.done, set))
    });
    let list = t.scroll_area(div().flex_col().gap(8.).children(none).children(rows)).flex_1().min_h_0();
    div().size_full().bg(t.background).p(24.).flex_col().gap(16.).child(field).child(filter).child(list)
}

/// Mount it with `ui.append(ui.root(), todos(theme).el())`.
fn todos(theme: Theme) -> View<Todos> {
    View::new(Todos { items: Vec::new(), typed: String::new(), only_open: false, theme }, draw)
}
```

## Two panes

A fixed side, and a main part that takes the rest. `min_w_0` and `min_h_0` let a flex child be smaller than what it holds,
which text that ends in "…" and scrolling need.

```rust
use organza::{El, div, text};
use organza_widgets::Theme;

fn panes(t: &Theme, names: &[&str], body: El) -> El {
    let rows = names.iter().map(|name| text(*name).text_size(t.text_size).text_color(t.text).truncate().px(16.).py(8.));
    let side = div().w(220.).flex_shrink_0().h_full().bg(t.surface).border_r(1.).border_color(t.border).flex_col();
    let side = side.child(t.scroll_area(div().flex_col().children(rows)).flex_1().min_h_0());
    let main = div().flex_1().min_w_0().h_full().p(24.).child(body);
    div().size_full().flex_row().bg(t.background).child(side).child(main)
}
```

## An app with a sidebar, a toolbar and a status bar

The state says which place is open. `sidebar_rail` takes the same places for a narrow window.

```rust
use organza::{El, View, div, text};
use organza_widgets::{SidebarItem, Theme};

#[derive(Default)]
struct Mail {
    place: usize,
    is_narrow: bool,
}

fn draw(m: &Mail, view: &View<Mail>) -> El {
    let t = Theme::light();
    let names = ["Inbox", "Sent", "Work"];
    let places = [SidebarItem::new(names[0]).badge("12"), names[1].into(), SidebarItem::new(names[2]).section("Labels")];
    let go = view.on_value(|m: &mut Mail, place| m.place = place);
    let sidebar = if m.is_narrow { t.sidebar_rail(places, m.place, go) } else { t.sidebar(places, m.place, go) };
    let narrow = view.on_value(|m: &mut Mail, on| m.is_narrow = on);
    let tools = t
        .toolbar()
        .access_label("Message")
        .child(t.button("Reply"))
        .child(div().flex_1())
        .child(t.toggle_button("Icons only", m.is_narrow, narrow));
    let page = div().flex_1().p(16.).child(text(names[m.place]).text_size(20.).text_color(t.text));
    let state = t.status_bar().child(text("Up to date")).child(div().flex_1()).child(text("12 new"));
    let main = div().flex_1().min_w_0().flex_col().child(tools).child(page).child(state);
    div().size_full().flex_row().bg(t.background).child(sidebar.access_label("Places")).child(main)
}

fn app() -> El {
    View::new(Mail::default(), draw).el()
}
```

## A window with tabs in its title bar

The window has no title bar of the system. `window_bar` leaves the buttons of macOS free, and draws those of Windows and Linux.
`TabAct::apply` changes the list of what is open. The tools that have no room are in a menu behind three dots.

```rust
use organza::{El, MenuItem, View, WindowOptions, div, text};
use organza_widgets::{SearchOptions, StripOptions, TabAct, Theme, WindowBarOptions};

struct Notes {
    open: Vec<String>,
    chosen: usize,
    query: String,
}

fn draw(n: &Notes, view: &View<Notes>) -> El {
    let t = Theme::light().compact();
    let act = view.on_value(|n: &mut Notes, act| match act {
        TabAct::Add => n.open.push("Untitled".into()),
        act => act.apply(&mut n.open, &mut n.chosen),
    });
    let tabs = t.tab_strip(n.open.clone(), n.chosen, &StripOptions::default(), act);
    let header = t.window_bar(div().px(6.).min_w_0().flex_row().child(tabs), &WindowBarOptions::default());
    let tools = ["Bold", "List", "Share"].map(|name| MenuItem::new(name, move |_| println!("{name}")));
    let search = view.on_value(|n: &mut Notes, words| n.query = words);
    let search = t.search_field(&n.query, &SearchOptions::default(), search);
    let bar = t.toolbar().child(t.tool_row(tools, "More")).child(search).child(t.primary_button("New"));
    let page = text(n.open.get(n.chosen).cloned().unwrap_or_default()).p(16.).text_color(t.text);
    div().size_full().flex_col().bg(t.background).child(header).child(bar).child(page)
}

fn app() -> El {
    View::new(Notes { open: vec!["Plan".into(), "Ideas".into()], chosen: 0, query: String::new() }, draw).el()
}

fn options() -> WindowOptions {
    // The bar is 40 high in the compact look, and the buttons of macOS are 14 high.
    WindowOptions { decorations: false, window_buttons: Some((14., 13.)), ..Default::default() }
}
```

## An editor with panels to move

The layout is in the state, so the app can save it and open a panel again. A panel keeps its state wherever the user puts it.

```rust
use organza::{El, View, div, text};
use organza_widgets::{DockLayout, DockOptions, DockPanel, Theme};

struct Editor {
    layout: DockLayout,
}

fn draw(editor: &Editor, view: &View<Editor>) -> El {
    let t = Theme::light();
    let panel = |id: &str, title: &str| {
        let content = div().flex_1().p(12.).child(text(format!("The panel {title}")).text_color(t.text));
        DockPanel::new(id, title, content)
    };
    let panels = [panel("files", "Files"), panel("code", "main.rs"), panel("terminal", "Terminal").closable()];
    let moved = view.on_value(|editor: &mut Editor, layout| editor.layout = layout);
    let dock = t.dock(panels, editor.layout.clone(), &DockOptions::default(), moved);
    let open = t.button("Terminal").on_click(view.on(|editor: &mut Editor| editor.layout.open("terminal")));
    div().size_full().flex_col().child(t.toolbar().child(open)).child(dock.flex_1())
}

/// `saved` is what `layout.to_string()` gave last time.
fn app(saved: &str) -> El {
    let first = DockLayout::row([(0.25, DockLayout::tabs(["files"])), (0.75, DockLayout::tabs(["code", "terminal"]))]);
    View::new(Editor { layout: saved.parse().unwrap_or(first) }, draw).el()
}
```

## A settings page

```rust
use organza::{El, View};
use organza_widgets::{Setting, SettingsOptions, SettingsPage, Theme};

#[derive(Default)]
struct Settings {
    page: usize,
    at_login: bool,
    size: usize,
}

fn draw(s: &Settings, view: &View<Settings>) -> El {
    let t = Theme::light();
    let login = t.switch(s.at_login, view.on_value(|s: &mut Settings, on| s.at_login = on));
    let size = t.segmented(&["Small", "Medium", "Large"], s.size, view.on_value(|s: &mut Settings, size| s.size = size));
    let pages = [
        SettingsPage::new("General")
            .group("Startup", [Setting::new("Open at login", login).hint("The app starts in the background")]),
        SettingsPage::new("Appearance").group("Text", [Setting::new("Text size", size).keywords("font zoom")]),
    ];
    let to = view.on_value(|s: &mut Settings, page| s.page = page);
    t.settings(pages, s.page, &SettingsOptions::default(), to).size_full()
}

fn app() -> El {
    View::new(Settings::default(), draw).el()
}
```

## A form with Reset

With a `Value` the app can read a widget and set it. `on_change` runs only for what the user does.

```rust
use organza::{El, Slot, Ui, div, text};
use organza_widgets::{Theme, Value};

fn settings(t: &Theme) -> El {
    let (name, volume, wifi, size) = (Slot::default(), Value::new(0.4), Value::new(true), Value::new(1));
    let label = |s: &str| text(s).text_size(t.text_size).text_color(t.text);
    let row = |s: &str, widget: El| div().flex_row().items_center().justify_between().gap(16.).child(label(s)).child(widget);
    let reset = {
        let (name, volume, wifi, size) = (name.clone(), volume.clone(), wifi.clone(), size.clone());
        move |ui: &mut Ui, _| {
            if let Some(id) = name.get() {
                ui.set_input_text(id, "Ada");
            }
            volume.set(ui, 0.4);
            wifi.set(ui, true);
            size.set(ui, 1);
        }
    };
    div()
        .w(360.)
        .flex_col()
        .gap(14.)
        .child(row("Name", t.text_field("Ada").slot(&name)))
        .child(row("Volume", t.slider(&volume, |_, _| {})))
        .child(row("Wi-Fi", t.switch(&wifi, |_, on| println!("Wi-Fi: {on}"))))
        .child(row("Size", t.select(&["Small", "Medium", "Large"], &size, |_, _| {})))
        .child(div().flex_row().justify_end().child(t.button("Reset").on_click(reset)))
}
```

## A form that says what is wrong

`field` puts the label over a control and the hint or the error under it, and the error follows from the state. Nothing is wrong
before the first try. `multi_select` takes several of many options, `time_field` a time of the day, and `code_field` a one-time code.

```rust
use organza::{El, View, div};
use organza_widgets::{Theme, Time, TimeOptions};

#[derive(Default)]
struct Booking {
    name: String,
    rooms: Vec<usize>,
    from: Option<Time>,
    code: String,
    tried: bool,
}

impl Booking {
    /// What is wrong with the name, the rooms, the time and the code.
    fn wrong(&self) -> [Option<&'static str>; 4] {
        [
            self.name.trim().is_empty().then_some("Write your name"),
            self.rooms.is_empty().then_some("Choose one room at least"),
            self.from.is_none().then_some("Say when you come"),
            (self.code.len() < 6).then_some("The code has six digits"),
        ]
    }
}

fn draw(form: &Booking, view: &View<Booking>) -> El {
    let t = Theme::light();
    let [name, rooms, from, code] = form.wrong().map(|wrong| wrong.filter(|_| form.tried));
    let name_field = t.text_field(&form.name).w_full().on_change(view.on_text(|s: &mut Booking, name| s.name = name.into()));
    let set_rooms = view.on_value(|s: &mut Booking, rooms| s.rooms = rooms);
    let set_from = view.on_value(|s: &mut Booking, from| s.from = from);
    let set_code = view.on_value(|s: &mut Booking, code| s.code = code);
    let hours = TimeOptions { first: Time::new(8, 0, 0), last: Time::new(18, 0, 0), ..Default::default() };
    let book = view.on(|s: &mut Booking| {
        s.tried = true;
        if s.wrong().iter().all(Option::is_none) {
            println!("booked for {}", s.name);
        }
    });
    div()
        .w(340.)
        .flex_col()
        .gap(16.)
        .child(t.field("Name", name_field).hint("As in your passport").error(name))
        .child(t.field("Rooms", t.multi_select(&["Blue", "Green", "Red"], &form.rooms, set_rooms).w_full()).error(rooms))
        .child(t.field("From", t.time_field(form.from, &hours, set_from)).hint("From 08:00 to 18:00").error(from))
        .child(t.field("Code", t.code_field("000-000", &form.code, set_code)).hint("We sent it to your phone").error(code))
        .child(div().flex_row().justify_end().child(t.primary_button("Book").on_click(book)))
}
```

## A dialog that asks first

The words on the button say what will be done. Without `danger` the button has the accent colour and the focus.

```rust
use organza::Ui;
use organza_widgets::{Confirm, Theme};

fn ask_to_delete(ui: &mut Ui, t: &Theme, name: &str, delete: impl FnOnce(&mut Ui) + 'static) {
    let question = Confirm::new(&format!("Delete “{name}”?"), "Delete", delete);
    t.open_confirm(ui, question.words("This cannot be undone.").danger());
}
```

## A dialog with a field in it

`open_dialog` gives the id that `close_overlay` takes. The buttons are made before the dialog, so they find the id in a cell.
Escape and a press beside the panel close it too. The first widget in it gets the focus, and afterwards the focus goes back.

```rust
use std::cell::Cell;
use std::rc::Rc;

use organza::{FONT_SEMIBOLD, NodeId, Slot, Ui, div, text};
use organza_widgets::Theme;

fn ask_for_name(ui: &mut Ui, t: &Theme, name: &str, rename: impl Fn(&mut Ui, String) + 'static) {
    let (dialog, field) = (Rc::new(Cell::new(None::<NodeId>)), Slot::default());
    let close = {
        let dialog = dialog.clone();
        move |ui: &mut Ui| {
            if let Some(id) = dialog.take() {
                ui.close_overlay(id);
            }
        }
    };
    let cancel = close.clone();
    let done = {
        let field = field.clone();
        move |ui: &mut Ui, _| {
            let name = field.get().and_then(|id| ui.input_text(id)).unwrap_or_default().to_string();
            close(ui);
            rename(ui, name);
        }
    };
    let content = div()
        .w(320.)
        .flex_col()
        .gap(16.)
        .child(text("Rename").text_size(17.).font_weight(FONT_SEMIBOLD).text_color(t.text))
        .child(t.field("Name", t.text_field(name).w_full().slot(&field)))
        .child(
            div()
                .flex_row()
                .justify_end()
                .gap(8.)
                .child(t.button("Cancel").on_click(move |ui, _| cancel(ui)))
                .child(t.primary_button("Rename").on_click(done)),
        );
    dialog.set(Some(t.open_dialog(ui, content)));
}
```

## A context menu

```rust
use organza::{El, Key, Menu, MenuItem, PointerButton, Ui, div, text};
use organza_widgets::Theme;

fn file_row(t: &Theme, name: &'static str) -> El {
    let theme = t.clone();
    div().px(12.).py(8.).child(text(name).text_size(t.text_size).text_color(t.text)).on_press(move |ui, _, press| {
        if press.button != PointerButton::Secondary {
            return false;
        }
        let copy = "cmd-c".parse::<Key>().expect("a key");
        let menu = Menu::new(name)
            .item(MenuItem::new("Copy", move |ui: &mut Ui| ui.copy_text(name)).shortcut(copy))
            .separator()
            .item(MenuItem::new("Delete", move |_: &mut Ui| println!("delete {name}")).danger());
        theme.open_menu(ui, press.pos, menu);
        true
    })
}
```

## A button with a menu

```rust
use organza::{El, Menu, MenuItem, div};
use organza_widgets::Theme;

fn actions(t: &Theme) -> El {
    let more = Menu::default()
        .item(MenuItem::new("Rename", |_| println!("rename")))
        .separator()
        .item(MenuItem::new("Delete", |_| println!("delete")).danger());
    let ways = Menu::new("More ways to save").item(MenuItem::new("Save a copy", |_| println!("copy")));
    let save = t.split_button("Save", ways, |_, _| println!("save"));
    div().flex_row().gap(8.).child(save).child(t.menu_button("Actions", more))
}
```

## A list with a search field

The rows are built again on each change, which costs little up to about 200 of them. A row that had the focus is gone then, so
someone who works with the keyboard gets it back on the new one. The chosen row has no `hover_bg`: it would cover its colour.

```rust
use std::cell::Cell;
use std::rc::Rc;

use organza::{El, Role, Slot, Ui, div, text};
use organza_widgets::Theme;

#[derive(Clone)]
struct Cities {
    theme: Theme,
    names: Rc<Vec<String>>,
    chosen: Rc<Cell<Option<usize>>>,
    search: Slot,
    list: Slot,
    chosen_row: Slot,
}

impl Cities {
    /// Mount it, then call `show` once.
    fn view(&self) -> El {
        let (t, page) = (&self.theme, self.clone());
        let search = t.text_field("").placeholder("Search").access_label("Search cities").w_full().slot(&self.search);
        let list = div().role(Role::List).flex_col().gap(2.).slot(&self.list);
        div()
            .w(260.)
            .h_full()
            .p(12.)
            .flex_col()
            .gap(12.)
            .child(search.on_change(move |ui, _| page.show(ui)))
            .child(t.scroll_area(list).flex_1().min_h_0())
    }

    fn show(&self, ui: &mut Ui) {
        let (Some(search), Some(list)) = (self.search.get(), self.list.get()) else { return };
        let wanted = ui.input_text(search).unwrap_or_default().to_lowercase();
        let found: Vec<_> = self.names.iter().enumerate().filter(|(_, name)| name.to_lowercase().contains(&wanted)).collect();
        ui.clear_children(list);
        if found.is_empty() {
            ui.append(list, text("Nothing has that name.").text_size(self.theme.text_size).text_color(self.theme.muted));
        }
        for (index, name) in found {
            ui.append(list, self.row(index, name));
        }
    }

    fn row(&self, index: usize, name: &str) -> El {
        let (t, page) = (&self.theme, self.clone());
        let is_chosen = self.chosen.get() == Some(index);
        div()
            .role(Role::ListItem)
            .access_selected(is_chosen)
            .px(12.)
            .py(8.)
            .rounded(t.radius)
            .when(is_chosen, |row| row.bg(t.accent).slot(&self.chosen_row))
            .when(!is_chosen, |row| row.hover_bg(t.hover))
            .focusable()
            .focus_ring(t.focus, 2., 0.)
            .child(text(name).text_size(t.text_size).text_color(if is_chosen { t.on_accent } else { t.text }).truncate())
            .on_click(move |ui, _| {
                page.chosen.set(Some(index));
                page.show(ui);
                if let (true, Some(row)) = (ui.used_keyboard(), page.chosen_row.get()) {
                    ui.focus_visible(row);
                }
            })
    }
}
```

## A button that takes something away

`danger_button` is red all over, for the button that does it. The label of a button has its own colour, so `.text_color` on it
changes nothing. A copy of the theme with other colours does it, for any widget.

```rust
use organza::{El, div};
use organza_widgets::Theme;

/// A quiet one for the page: red words.
fn delete_button(t: &Theme) -> El {
    Theme { text: t.danger, ..t.clone() }.button("Delete")
}

/// The two at the foot of a page that says what is lost.
fn delete_for_good(t: &Theme) -> El {
    div().flex_row().gap(8.).child(t.button("Keep it")).child(t.danger_button("Delete for good"))
}
```

## A list of 100,000 rows

Up to about 200 rows, append them all. Above that use `VirtualGrid`, which keeps only the cells in view and gives a cell that
leaves to the row that comes. `make` builds an empty cell with its handlers, and `fill` has to set everything that differs
between rows. A handler is made once for many rows, so it reads its row from a cell that `fill` sets. Call `update` in
`App::frame`, and after each change of the data `set_count`, also with the same count: then `update` fills every cell again.

```rust
use std::cell::Cell;
use std::rc::Rc;

use organza::{App, FrameInfo, GridCell, GridShape, Slot, Ui, VirtualGrid, div, text};
use organza_widgets::Theme;

struct Row {
    words: Slot,
    index: Rc<Cell<usize>>,
}

struct Log {
    lines: Vec<String>,
    theme: Theme,
    grid: VirtualGrid<Row>,
}

impl Log {
    /// Give the result to `run`: `run(options, move |ui| Box::new(Log::new(ui, theme, lines)))`.
    fn new(ui: &mut Ui, theme: Theme, lines: Vec<String>) -> Log {
        let body = Slot::default();
        ui.append(ui.root(), theme.scroll_area(div().slot(&body)).size_full());
        let mut grid = VirtualGrid::new(body.get().expect("mounted"), GridShape::rows(32.));
        grid.set_count(lines.len());
        Log { lines, theme, grid }
    }
}

impl App for Log {
    fn frame(&mut self, ui: &mut Ui, _: &FrameInfo) {
        let t = &self.theme;
        let mut make = |_: &mut Ui| {
            let row = Row { words: Slot::default(), index: Rc::default() };
            let (label, index) = (text("").text_size(t.text_size).text_color(t.text).truncate(), row.index.clone());
            let cell = div().px(12.).flex_row().items_center().hover_bg(t.hover).child(label.slot(&row.words));
            (cell.on_click(move |_, _| println!("line {}", index.get())), row)
        };
        let mut fill = |ui: &mut Ui, cell: &mut GridCell<Row>| {
            cell.state.index.set(cell.index);
            ui.set_text(cell.state.words.get().expect("the cell is live"), &self.lines[cell.index]);
        };
        self.grid.update(ui, &mut make, &mut fill);
    }
}
```

## A table that sorts

The app keeps the rows, and the table asks for the words of a cell when its row comes into view. Sort and filter your own data,
then the table shows it: by itself after `on_sort`, after `refresh` with the new number of rows else. `row` is the place in the
order of now, so look the record up before you keep it. Numbers go in a column with `.right()`.

```rust
use std::cell::RefCell;
use std::rc::Rc;

use organza::{El, Ui, div};
use organza_widgets::{Column, Theme};

struct Invoice {
    client: String,
    cents: i64,
}

fn invoices(t: &Theme, invoices: Vec<Invoice>) -> El {
    let count = invoices.len();
    let invoices = Rc::new(RefCell::new(invoices));
    let (shown, sorted, opened, removed) = (invoices.clone(), invoices.clone(), invoices.clone(), invoices);
    let columns = [Column::new("Client", 260.), Column::new("Sum", 110.).right()];
    let table = t
        .table(columns, count, move |row, column| {
            let invoice = &shown.borrow()[row];
            match column {
                0 => invoice.client.clone(),
                _ => format!("{}.{:02}", invoice.cents / 100, invoice.cents % 100),
            }
        })
        .on_sort(move |_, column, down| {
            let mut invoices = sorted.borrow_mut();
            match column {
                0 => invoices.sort_by(|a, b| a.client.cmp(&b.client)),
                _ => invoices.sort_by_key(|invoice| invoice.cents),
            }
            if down {
                invoices.reverse();
            }
        })
        .on_open(move |_, row| println!("open {}", opened.borrow()[row].client));
    let chosen = table.clone();
    let remove = t.button("Remove").on_click(move |ui: &mut Ui, _| {
        let Some(row) = chosen.selected() else { return };
        removed.borrow_mut().remove(row);
        let count = removed.borrow().len();
        chosen.refresh(ui, count);
    });
    let buttons = div().flex_row().child(remove);
    div().size_full().p(16.).flex_col().gap(12.).child(table.el().flex_1().min_h_0()).child(buttons)
}
```

## A tree of folders

Give each item an id of your own, such as its place in a `Vec`. `on_open` runs for what has nothing under it; a folder opens and
closes by itself. After a change give all items again with `set_items`: by their ids they stay open and selected.

```rust
use organza::El;
use organza_widgets::{Theme, TreeItem};

struct Folder {
    name: &'static str,
    notes: Vec<&'static str>,
}

fn notes(t: &Theme, folders: &[Folder]) -> El {
    let items = folders.iter().enumerate().map(|(at, folder)| {
        // A thousand ids for each folder, of which the first is its own.
        let id = at * 1000;
        let notes = folder.notes.iter().enumerate().map(|(n, name)| TreeItem::new(id + n + 1, *name));
        TreeItem::new(id, folder.name).children(notes)
    });
    let tree = t.tree(items).on_open(|_, id| println!("note {} of folder {}", id % 1000, id / 1000));
    tree.el().w(240.).h_full()
}
```

## Slow work in a thread

A handler runs on the main thread, so what takes longer than a few milliseconds goes into a thread. `on_main` brings the
result back. `Rc`, `Slot` and `Theme` stay on the main thread: a `NodeId` may go along.

```rust
use organza::{El, Slot, div, text};
use organza_desktop::on_main;
use organza_widgets::Theme;

fn word_count(t: &Theme, path: std::path::PathBuf) -> El {
    let result = Slot::default();
    let shown = result.clone();
    let count = t.button("Count the words").on_click(move |ui, button| {
        let (Some(label), path) = (shown.get(), path.clone()) else { return };
        ui.set_disabled(button, true);
        ui.set_text(label, "Counting…");
        std::thread::spawn(move || {
            let said = match std::fs::read_to_string(&path) {
                Ok(s) => format!("{} words", s.split_whitespace().count()),
                Err(e) => format!("Cannot read the file: {e}"),
            };
            on_main(move |ui| {
                ui.set_text(label, &said);
                ui.set_disabled(button, false);
            });
        });
    });
    div().flex_row().items_center().gap(12.).child(count).child(text("").text_size(t.text_size).text_color(t.muted).slot(&result))
}
```

## A file that loads while the window is open

What goes through `on_main` has to be `Send`, and a page with `Rc` in it is not. So the thread puts the data into a channel and
only wakes the window, and `App::frame` takes it out.

```rust
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, channel};

use organza::{App, FrameInfo, Slot, Ui, text};
use organza_desktop::on_main;

struct Reader {
    label: Slot,
    loading: Option<Receiver<std::io::Result<String>>>,
}

impl Reader {
    fn new(ui: &mut Ui, path: PathBuf) -> Reader {
        let label = Slot::default();
        ui.append(ui.root(), text("Loading…").slot(&label));
        let (send, receive) = channel();
        std::thread::spawn(move || {
            if send.send(std::fs::read_to_string(path)).is_ok() {
                on_main(|ui| ui.request_frame());
            }
        });
        Reader { label, loading: Some(receive) }
    }
}

impl App for Reader {
    fn frame(&mut self, ui: &mut Ui, _: &FrameInfo) {
        let Some(loaded) = self.loading.as_ref().and_then(|from| from.try_recv().ok()) else { return };
        self.loading = None;
        let said = loaded.map_or_else(|e| format!("Cannot read the file: {e}"), |s| format!("{} lines", s.lines().count()));
        if let Some(id) = self.label.get() {
            ui.set_text(id, &said);
        }
    }
}
```

## Shortcuts

`cmd` is Ctrl on Windows and Linux. A key goes to the focused node and its ancestors first, and to `App::key` after them.

```rust
use organza::{App, Key, KeyParseError, Keymap, Ui};

struct Editor {
    keys: Keymap,
}

impl Editor {
    fn new() -> Result<Editor, KeyParseError> {
        let keys = Keymap::new().bind("cmd-s", |_| println!("save"))?.bind("cmd-k cmd-b", |ui| ui.blur())?;
        Ok(Editor { keys })
    }
}

impl App for Editor {
    fn key(&mut self, ui: &mut Ui, key: &Key) -> bool {
        self.keys.press(ui, key)
    }
}
```

## A timer

For one node, `ui.after(id, wait, |ui, id| …)` calls once and sleeps until then: a message that goes, a search that waits until
the typing stops. For the whole app, `wake_at` does the same. Ask again in every frame.

```rust
use std::time::{Duration, Instant};

use organza::{App, FrameInfo, Slot, Ui, text};

struct Clock {
    seconds: u32,
    next: Instant,
    label: Slot,
}

impl Clock {
    fn new(ui: &mut Ui) -> Clock {
        let label = Slot::default();
        ui.append(ui.root(), text("0").tabular_numbers().slot(&label));
        Clock { seconds: 0, next: Instant::now() + Duration::from_secs(1), label }
    }
}

impl App for Clock {
    fn frame(&mut self, ui: &mut Ui, info: &FrameInfo) {
        while info.time >= self.next {
            self.seconds += 1;
            self.next += Duration::from_secs(1);
        }
        if let Some(id) = self.label.get() {
            ui.set_text(id, &self.seconds.to_string());
        }
        ui.wake_at(self.next);
    }
}
```

## A notice that goes away

Make one `Toasts` for the window and clone it into the handlers. A notice goes after five seconds, or after ten with a word to
press.

```rust
use std::cell::Cell;
use std::rc::Rc;

use organza::{El, Slot, Ui, div, text};
use organza_widgets::Theme;

fn cart(t: &Theme) -> El {
    let (toasts, count, label) = (t.toasts(), Rc::new(Cell::new(3)), Slot::default());
    let words = |n: i32| format!("{n} in the cart");
    let set = {
        let (count, label) = (count.clone(), label.clone());
        move |ui: &mut Ui, to: i32| {
            count.set(to);
            if let Some(id) = label.get() {
                ui.set_text(id, &words(to));
            }
        }
    };
    let clear = t.button("Empty the cart").on_click(move |ui, _| {
        let (before, undo) = (count.get(), set.clone());
        set(ui, 0);
        toasts.show_with(ui, "The cart is empty", "Undo", move |ui| undo(ui, before));
    });
    let shown = text(words(3)).slot(&label).text_size(t.text_size).text_color(t.text);
    div().flex_row().items_center().gap(12.).child(shown).child(clear)
}
```

## A chart

The state holds the values, and the chart changes what differs. Bars start at zero, so use a line for values that are far from it.
Keep the names short: when they have no room, some are left out.

```rust
use organza::{El, View, div};
use organza_widgets::{Series, Theme};

struct Load {
    percent: Vec<f64>,
}

fn draw(load: &Load, view: &View<Load>) -> El {
    let t = Theme::light();
    let hours = (0..load.percent.len()).map(|hour| format!("{hour}:00"));
    let chart = t.chart(hours, [Series::area("", load.percent.iter().copied())]).range(0. ..=100.);
    let chart = chart.format(|v| format!("{v:.0} %")).el().access_label("Load by hour");
    let measure = t.button("Measure").on_click(view.on(|load: &mut Load| {
        let next = (load.percent.len() * 37 % 100) as f64;
        load.percent.push(next);
    }));
    div().size_full().flex_col().items_start().gap(12.).p(16.).child(chart).child(measure)
}

fn app() -> El {
    View::new(Load { percent: vec![12., 30., 24.] }, draw).el()
}
```

## A drawing of your own

A canvas draws in points from its own upper left corner, with its size in `c.size`. After the data changed call
`ui.repaint(id)`. Give `polyline` an opaque colour: a see-through one shows a dot at each joint. A canvas has no text: put
labels around it.

```rust
use std::cell::RefCell;
use std::rc::Rc;

use organza::{El, Point, Role, canvas, point};
use organza_widgets::Theme;

fn trend(t: &Theme, values: Rc<RefCell<Vec<f32>>>) -> El {
    let (line, fill, base) = (t.accent, t.accent.opacity(0.15), t.border);
    canvas(move |c| {
        let values = values.borrow();
        let top = values.iter().copied().fold(1., f32::max);
        let step = c.size.w / (values.len().max(2) - 1) as f32;
        let at = |(i, v): (usize, &f32)| point(i as f32 * step, c.size.h - 2. - v / top * (c.size.h - 4.));
        let points: Vec<Point> = values.iter().enumerate().map(at).collect();
        let bottom = c.size.h;
        c.area(&points, bottom, fill);
        c.line(point(0., bottom - 0.5), point(c.size.w, bottom - 0.5), 1., base);
        c.polyline(&points, 2., line);
    })
    .role(Role::Image)
    .access_label("Sales by week")
    .w_full()
    .h(160.)
}
```

## An icon button

The icons that come with Organza are in `organza::icons`. Any other is `Icon::from_svg`. Add an icon once and keep its
`IconId`. The name of the button is for screen readers, and the tooltip shows it to everyone else.

```rust
use organza::{El, Icon, Ui, icons};
use organza_widgets::Theme;

fn add_button(ui: &mut Ui, t: &Theme) -> El {
    let plus = ui.add_icon(Icon::from_svg(icons::PLUS).expect("a valid icon"));
    t.tooltip(t.icon_button(plus, "New note").on_click(|_, _| println!("new note")), "New note")
}
```

## A card with people in it, and what to show when there is none

`callout` is for what stays in the page, and `toasts` for what goes by itself. The badge is one text node, so `ui.set_text` on
its slot changes the count.

```rust
use organza::{El, div, text};
use organza_widgets::{Theme, Tone};

struct Person {
    name: String,
    is_new: bool,
}

fn people(t: &Theme, people: &[Person], failed: bool) -> El {
    let row = |person: &Person| {
        let name = text(&*person.name).flex_1().min_w_0().truncate().text_size(t.text_size).text_color(t.text);
        div()
            .flex_row()
            .items_center()
            .gap(10.)
            // The name stands beside it, so a screen reader need not hear it twice.
            .child(t.avatar(&person.name, None).access_hidden())
            .child(name)
            .when(person.is_new, |row| row.child(t.badge("New", Tone::Success)))
    };
    let mut card = t.group_box("People").w(320.);
    if failed {
        card = card.child(t.callout(Tone::Danger, "", "The list could not be loaded.").access_label("Error"));
    }
    if people.is_empty() {
        let add = t.button("Invite someone").on_click(|_, _| println!("invite"));
        return card.child(t.empty_state("Nobody here yet", "People you invite are listed here.").child(add));
    }
    card.child(t.divider()).children(people.iter().map(row))
}
```

## Tabs

`tabs` makes every page now and shows one. Give it the height that the pages may take. A `Value` lets the app turn the page.

```rust
use organza::{El, div, text};
use organza_widgets::{Theme, Value};

fn mailbox(t: &Theme) -> El {
    let page = Value::new(0);
    let words = |s: &str| text(s).text_size(t.text_size).text_color(t.text);
    let rows = (1..=40).map(|n| words(&format!("Letter {n}")).px(12.).py(6.));
    let letters = t.scroll_area(div().flex_col().py(8.).children(rows)).flex_1().min_h_0();
    let empty = div().p(16.).flex_col().items_start().gap(12.).child(words("No drafts yet."));
    let go = page.clone();
    let drafts = empty.child(t.button("Back to the letters").on_click(move |ui, _| go.set(ui, 0)));
    t.tabs([("Inbox", letters), ("Drafts", drafts)], &page, |_, page| println!("page {page}")).size_full()
}
```

## One of a few

`segmented` for two to five short words, `radio_group` for longer ones, `select` for many. All take and give an index.

```rust
use organza::{El, div};
use organza_widgets::Theme;

fn choices(t: &Theme) -> El {
    div()
        .flex_col()
        .gap(16.)
        .child(t.segmented(&["Day", "Week", "Month"], 1, |_, chosen| println!("{chosen}")).access_label("Show"))
        .child(t.radio_group(&["Every new letter", "Only those to me"], 0, |_, _| {}).access_label("Tell me of"))
        .child(t.select(&["Oslo", "Paris", "Rome", "Vienna"], 2, |_, _| {}).access_label("City"))
}
```

## Several pages: numbers and steps

`pagination` counts from 0. A `stepper` goes back by a press, and on by the button of the page.

```rust
use organza::{El, div};
use organza_widgets::{Theme, Value};

fn order(t: &Theme) -> El {
    let at = Value::new(0);
    let steps = t.stepper(&["Address", "Payment", "Check"], &at, |_, step| println!("back to {step}")).w_full();
    let next = t.primary_button("Next").on_click(move |ui, _| at.set(ui, (at.get() + 1).min(3)));
    let orders = t.pagination(0, 20, |_, page| println!("page {page}")).access_label("Pages");
    div().flex_col().items_start().gap(16.).child(steps).child(next).child(orders)
}
```

## A number, a date and one of many

`combobox` for more options than a menu can hold: it finds them as the user types. A date is `None` until one is chosen. The
calendar has no clock: give it `today`.

```rust
use organza::{El, div};
use organza_widgets::{CalendarOptions, Date, Theme, Value};

fn booking(t: &Theme, cities: &[&str], today: Date) -> El {
    let (people, date) = (Value::new(2.), Value::new(None));
    let options = CalendarOptions { today: Some(today), first: Some(today), ..Default::default() };
    let book = {
        let (people, date) = (people.clone(), date.clone());
        t.primary_button("Book").on_click(move |_, _| match date.get() {
            Some(date) => println!("{} people on {date}", people.get()),
            None => println!("choose a date first"),
        })
    };
    div()
        .flex_col()
        .items_start()
        .gap(12.)
        .child(t.combobox(cities, 0, |_, index| println!("city {index}")).access_label("City"))
        .child(t.date_picker(&date, &options, |_, _| {}))
        .child(t.number_field(&people, 1. ..=9., 1., |_, _| {}).access_label("People"))
        .child(book)
}
```

## A command palette

It takes the `Menu` that the menu bar and a context menu take. Make the menu when it opens, so it fits the moment.

```rust
use organza::{El, Key, Menu, MenuItem, Ui, div};
use organza_widgets::Theme;

fn commands() -> Menu {
    Menu::new("Commands")
        .item(MenuItem::new("New note", |_: &mut Ui| println!("new")).shortcut("cmd-n".parse().expect("a key")))
        .item(MenuItem::new("Move to the archive", |_: &mut Ui| println!("archive")))
        .item(MenuItem::new("Delete note", |_: &mut Ui| println!("delete")).danger())
}

/// The page, over which `cmd-shift-p` opens the palette.
fn with_palette(t: &Theme, page: El) -> El {
    let t = t.clone();
    div().size_full().child(page).on_key(move |ui, _, key: &Key| {
        let opens = key.command && key.shift && key.name == "p";
        if opens {
            t.open_palette(ui, commands(), "Type a command");
        }
        opens
    })
}
```

## A first page with a moving background

One moving background on a page is enough, and none belongs behind text that somebody reads for long. The words lie on frosted
glass, so that they are read over every colour.

```rust
use organza::{El, div, rgb, rgba, text};
use organza_shaders::borealis;

pub fn welcome(title: &str, line: &str, start: El) -> El {
    let white = rgb(0xffffff);
    let card = div()
        .w(420.)
        .p(28.)
        .rounded(20.)
        .bg(rgba(0x0c0c1466))
        .border(1.)
        .border_color(rgba(0xffffff29))
        .backdrop_blur(18.)
        .flex_col()
        .items_start()
        .gap(12.)
        .child(text(title).text_size(34.).font_weight(700).text_color(white))
        .child(text(line).text_size(15.).text_color(white.opacity(0.8)))
        .child(start);
    div().size_full().bg_shader(borealis().speed(0.7).max_fps(30.)).flex_col().items_center().justify_center().child(card)
}
```

## A panel beside a button, or from the edge

A popover for a few settings, a drawer for more. Both give the focus back when they close. Their content is made when they open,
so it shows the data of that moment.

```rust
use organza::{El, div};
use organza_widgets::{DrawerSide, Theme, Value};

fn tools(t: &Theme) -> El {
    let (popover, drawer, unread) = (t.clone(), t.clone(), Value::new(false));
    let filter = t.button("Filter").on_click(move |ui, button| {
        // The `Value` lives on, so the box is as the user left it when the panel opens again.
        popover.open_popover(ui, button, popover.checkbox("Only unread", &unread, |_, _| {}));
    });
    let places = t.button("Places").on_click(move |ui, _| {
        let rows = ["Inbox", "Sent", "Archive"].map(|name| drawer.button(name));
        drawer.open_drawer(ui, DrawerSide::Left, div().flex_col().gap(8.).children(rows));
    });
    div().flex_row().gap(8.).child(filter).child(places)
}
```

## A progress bar

Set its `Value` as the work goes on: that lays out the bar alone. A spinner says only that something goes on, so hide it after.

```rust
use organza::{El, Ui, div};
use organza_widgets::{Theme, Value};

fn download(t: &Theme) -> El {
    let done = Value::new(0.);
    let bar = t.progress(&done).flex_1().access_label("Download");
    let more = t.button("More").on_click(move |ui: &mut Ui, _| {
        let to = done.get() + 0.25;
        done.set(ui, to); // clamped to 1
    });
    div().w(320.).flex_row().items_center().gap(12.).child(t.spinner()).child(bar).child(more)
}
```

## A divider to drag

`split_row` for a sidebar, `split_column` for a panel below. Keep the width in a `Value` to hide the sidebar and bring it back.

```rust
use std::cell::Cell;

use organza::{El, div};
use organza_widgets::{Theme, Value};

fn split(t: &Theme, left: El, right: El) -> El {
    let (width, before) = (Value::new(240.), Cell::new(240.));
    let side = width.clone();
    let toggle = t.button("Sidebar").on_click(move |ui, _| {
        let now = side.get();
        if now > 0. {
            before.set(now);
        }
        side.set(ui, if now > 0. { 0. } else { before.get() });
    });
    let bar = div().flex_row().p(8.).child(toggle);
    let panes = t.split_row(left, right, &width, 0. ..=480., |_, width| println!("{width}"));
    div().size_full().flex_col().child(bar).child(panes.flex_1().min_h_0())
}
```

## A chat

The chat is a handle that the app keeps. A message can hold any element, such as the document of the next recipe.

```rust
use organza::{El, div};
use organza_widgets::{ChatMessage, Theme};

fn talk(t: &Theme) -> El {
    let chat = t.chat([ChatMessage::by("Ada", "Did the build work?").time("10:32")]);
    let sent = chat.clone();
    let field = t.text_area("").placeholder("Message").w_full().enter_submits().on_submit(move |ui, field| {
        let words = ui.input_text(field).unwrap_or_default().trim().to_string();
        if !words.is_empty() {
            sent.push(ui, ChatMessage::own(words));
            sent.set_typing(ui, "Ada writes …");
            ui.set_input_text(field, "");
        }
    });
    div().size_full().flex_col().gap(8.).p(12.).bg(t.background).child(chat.el().flex_1()).child(field)
}
```

## An answer that streams in

`MarkdownView::set` takes the whole text so far and changes only what is new.

```rust
use std::cell::RefCell;
use std::rc::Rc;

use organza::{El, Ui};
use organza_markdown::{MarkdownStyle, MarkdownView};
use organza_widgets::Theme;

#[derive(Clone)]
struct Answer {
    view: Rc<RefCell<MarkdownView>>,
    text: Rc<RefCell<String>>,
}

impl Answer {
    fn new(t: &Theme) -> (Answer, El) {
        let mut view = MarkdownView::new(MarkdownStyle::new(t));
        let page = view.build("");
        (Answer { view: Rc::new(RefCell::new(view)), text: Rc::default() }, page)
    }

    fn push(&self, ui: &mut Ui, piece: &str) {
        self.text.borrow_mut().push_str(piece);
        self.view.borrow_mut().set(ui, &self.text.borrow());
    }
}
```

## A test that clicks and types

`FakeText` is a font with letters of one width, so this needs no window, no GPU and no fonts. Call `prepare` after each event:
it is the frame. What has no slot, such as a button in a dialog, `with_words` finds by its text. The words of a button are a
node in it, and a press on them is a press on the button. A right click is `Event::ButtonDown` with
`PointerButton::Secondary`, then `Event::MouseUp`. To read what was copied, give the page a `Clipboard` of your own with
`ui.set_clipboard`.

```rust
use organza::{Event, NodeId, Ui};

/// The first node in the page or in what lies above it that shows `words`.
fn with_words(ui: &Ui, words: &str) -> Option<NodeId> {
    fn search(ui: &Ui, id: NodeId, words: &str) -> Option<NodeId> {
        if ui.text(id) == Some(words) {
            return Some(id);
        }
        ui.children(id).into_iter().find_map(|child| search(ui, child, words))
    }
    ui.overlays().into_iter().rev().chain([ui.root()]).find_map(|top| search(ui, top, words))
}

fn click(ui: &mut Ui, id: NodeId) {
    let pos = ui.bounds(id).expect("laid out").center();
    ui.dispatch(Event::MouseDown { pos });
    ui.dispatch(Event::MouseUp { pos });
    ui.prepare();
}

#[test]
fn a_click_and_a_word() {
    use organza::text::FakeText;
    use organza::{EditCommand, Slot, div, size, text};
    use organza_widgets::Theme;

    let (t, name, hello) = (Theme::light(), Slot::default(), Slot::default());
    let (from, to) = (name.clone(), hello.clone());
    let page = div()
        .size_full()
        .flex_col()
        .child(t.text_field("").slot(&name))
        .child(text("").slot(&hello))
        .child(t.button("Greet").on_click(move |ui, _| {
            let said = format!("Hello, {}", ui.input_text(from.get().unwrap()).unwrap_or_default());
            ui.set_text(to.get().unwrap(), &said);
        }));
    let mut ui = Ui::new(Box::new(FakeText::default()), size(400., 300.), 1., page);
    ui.prepare();

    ui.focus(name.get().unwrap());
    ui.edit(EditCommand::Insert("Ada".into()));
    ui.prepare();
    let greet = with_words(&ui, "Greet").expect("the button is there");
    click(&mut ui, greet);
    assert_eq!(ui.text(hello.get().unwrap()), Some("Hello, Ada"));
}
```
