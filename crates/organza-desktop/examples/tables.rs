//! A list of songs in a table and folders of them in a tree: `cargo run -p organza-desktop --example tables`.
//! Select several, drag them, and press the second button for a menu with other menus in it.
//!
//! With `--driven` it answers each line that comes to its standard input with what the page shows, so that a program
//! that uses the mouse and the keyboard of the system can tell what they did: `.github/live` does that in CI.

use std::cell::{Cell, RefCell};
use std::io::Write;
use std::rc::Rc;

use organza::{El, Icon, IconId, Menu, MenuItem, PointerButton, PressEvent, Ui, div, icons, text};
use organza_desktop::{WindowOptions, dark_appearance, on_main, run};
use organza_widgets::{Column, Table, Theme, Tree, TreeItem, TreePlace};

/// What the page shows. The menus change it, and so do the table and the tree.
struct Songs {
    /// The title, and the length in seconds.
    list: RefCell<Vec<(String, u32)>>,
    repeat: Cell<bool>,
    by_length: Cell<bool>,
    falling: Cell<bool>,
    table: RefCell<Option<Table>>,
}

impl Songs {
    /// Sorts the list. The table knows its rows by their number, so the selected songs are selected again after it.
    fn sort(&self, ui: &mut Ui) {
        let table = self.table.borrow().clone();
        let rows = table.as_ref().map(Table::selected_rows).unwrap_or_default();
        let mut list = self.list.borrow_mut();
        let selected: Vec<String> = rows.into_iter().map(|row| list[row].0.clone()).collect();
        list.sort();
        if self.by_length.get() {
            list.sort_by_key(|song| song.1);
        }
        if self.falling.get() {
            list.reverse();
        }
        let count = list.len();
        let rows: Vec<usize> = (0..count).filter(|&row| selected.contains(&list[row].0)).collect();
        drop(list);
        self.show(ui, count);
        if let Some(table) = table {
            table.select_rows(ui, rows);
        }
    }

    fn show(&self, ui: &mut Ui, count: usize) {
        if let Some(table) = &*self.table.borrow() {
            table.refresh(ui, count);
        }
    }

    /// Takes the selected songs out of the list.
    fn remove(&self, ui: &mut Ui) {
        let Some(table) = self.table.borrow().clone() else { return };
        for row in table.selected_rows().into_iter().rev() {
            self.list.borrow_mut().remove(row);
        }
        table.select(ui, None);
        let count = self.list.borrow().len();
        self.show(ui, count);
    }
}

/// The menu of the list, which is in the menu bar of macOS and opens at the pointer.
fn menu(songs: &Rc<Songs>) -> Menu {
    /// An item that has a check mark while `cell` is `on`, and makes it so.
    fn choice(songs: &Rc<Songs>, title: &str, cell: fn(&Songs) -> &Cell<bool>, on: bool) -> MenuItem {
        let (sets, shows) = (songs.clone(), songs.clone());
        let item = MenuItem::new(title, move |ui: &mut Ui| {
            cell(&sets).set(on);
            sets.sort(ui);
        });
        item.checked_when(move |_| cell(&shows).get() == on)
    }
    let order = Menu::new("Order").item(choice(songs, "Rising", |songs| &songs.falling, false)).item(choice(
        songs,
        "Falling",
        |songs| &songs.falling,
        true,
    ));
    let sort = Menu::new("Sort by")
        .item(choice(songs, "Title", |songs| &songs.by_length, false))
        .item(choice(songs, "Length", |songs| &songs.by_length, true))
        .separator()
        .submenu(order);
    let (turns, shows, removes) = (songs.clone(), songs.clone(), songs.clone());
    Menu::new("Songs")
        .item(
            MenuItem::new("Repeat", move |_: &mut Ui| turns.repeat.set(!turns.repeat.get()))
                .checked_when(move |_| shows.repeat.get()),
        )
        .submenu(sort)
        .separator()
        .item(MenuItem::new("Remove", move |ui: &mut Ui| removes.remove(ui)).danger())
}

/// The table, whose rows go where the user drags them.
fn table(theme: &Theme, songs: &Rc<Songs>, note: IconId) -> Table {
    let (shown, sorted, moved) = (songs.clone(), songs.clone(), songs.clone());
    let table = theme
        .table([Column::new("Song", 200.), Column::new("Length", 80.).right()], songs.list.borrow().len(), {
            move |row, column| {
                let (title, length) = &shown.list.borrow()[row];
                if column == 0 { title.clone() } else { format!("{}:{:02}", length / 60, length % 60) }
            }
        })
        .icon(0, move |_| Some(note))
        .on_select_rows(|_, _| {})
        .on_sort(move |ui, column, down| {
            sorted.by_length.set(column == 1);
            sorted.falling.set(down);
            sorted.sort(ui);
        })
        .on_move(move |_, rows, before| {
            let mut list = moved.list.borrow_mut();
            let at = before - rows.iter().filter(|&&row| row < before).count();
            let taken: Vec<_> = rows.iter().rev().map(|&row| list.remove(row)).collect();
            list.splice(at..at, taken.into_iter().rev());
        });
    *songs.table.borrow_mut() = Some(table.clone());
    table
}

/// A folder of songs, or a song when it has no folder icon.
#[derive(Clone)]
struct Entry {
    id: usize,
    name: &'static str,
    /// What is in it, for a folder.
    inside: Option<Vec<Entry>>,
}

impl Entry {
    fn item(&self, folder: IconId, note: IconId) -> TreeItem {
        let item = TreeItem::new(self.id, self.name);
        match &self.inside {
            Some(inside) => item.icon(folder).folder().children(inside.iter().map(|entry| entry.item(folder, note))),
            None => item.icon(note),
        }
    }
}

/// Takes the entry `id` out of `entries`, wherever it is.
fn take(entries: &mut Vec<Entry>, id: usize) -> Option<Entry> {
    if let Some(at) = entries.iter().position(|entry| entry.id == id) {
        return Some(entries.remove(at));
    }
    entries.iter_mut().find_map(|entry| take(entry.inside.as_mut()?, id))
}

/// Puts `new` where the user let them go. Returns whether the place is there.
fn put(entries: &mut Vec<Entry>, place: TreePlace, new: &[Entry]) -> bool {
    let (TreePlace::Before(id) | TreePlace::After(id) | TreePlace::Into(id)) = place;
    let Some(at) = entries.iter().position(|entry| entry.id == id) else {
        return entries.iter_mut().filter_map(|entry| entry.inside.as_mut()).any(|inside| put(inside, place, new));
    };
    match (place, &mut entries[at].inside) {
        (TreePlace::Into(_), Some(inside)) => inside.extend_from_slice(new),
        (TreePlace::Before(_), _) => _ = entries.splice(at..at, new.iter().cloned()),
        _ => _ = entries.splice(at + 1..at + 1, new.iter().cloned()),
    }
    true
}

/// The tree, whose items go where the user drags them.
fn tree(theme: &Theme, folder: IconId, note: IconId) -> Tree {
    let song = |id, name| Entry { id, name, inside: None };
    let entries = vec![
        Entry { id: 1, name: "Evening", inside: Some(vec![song(2, "Nocturne"), song(3, "Berceuse")]) },
        Entry { id: 4, name: "Morning", inside: Some(Vec::new()) },
        song(5, "Aubade"),
        song(6, "Etude"),
    ];
    let items = move |entries: &[Entry]| entries.iter().map(|entry| entry.item(folder, note)).collect::<Vec<_>>();
    let shown = Rc::new(RefCell::new(None::<Tree>));
    let (handle, first) = (shown.clone(), items(&entries));
    let entries = RefCell::new(entries);
    let tree = theme.tree(first).on_select_items(|_, _| {}).on_move(move |ui, ids, place| {
        let mut entries = entries.borrow_mut();
        let moved: Vec<Entry> = ids.into_iter().filter_map(|id| take(&mut entries, id)).collect();
        put(&mut entries, place, &moved);
        if let Some(tree) = &*handle.borrow() {
            tree.set_items(ui, items(&entries));
        }
    });
    *shown.borrow_mut() = Some(tree.clone());
    tree
}

fn page(ui: &mut Ui, theme: &Theme, songs: &Rc<Songs>) -> El {
    let folder = ui.add_icon(Icon::from_svg(icons::FOLDER).expect("an icon"));
    let note = ui.add_icon(Icon::from_svg(icons::STAR).expect("an icon"));
    let heading = |title: &str| text(title).text_size(theme.text_size).text_color(theme.muted);
    let column = |title: &str, el: El| div().flex_col().gap(8.).child(heading(title)).child(el.flex_1());
    let (colors, songs) = (theme.clone(), songs.clone());
    let list = table(theme, &songs, note).el().on_press(move |ui, _, press: PressEvent| {
        let is_second = press.button == PointerButton::Secondary;
        if is_second {
            colors.open_menu(ui, press.pos, menu(&songs));
        }
        is_second
    });
    div()
        .size_full()
        .bg(theme.background)
        .p(16.)
        .flex_row()
        .gap(16.)
        .child(column("Folders", tree(theme, folder, note).el()).w(220.))
        .child(column("Songs", list).flex_1())
}

/// Writes down what a screen reader finds on the page.
fn tell(ui: &mut Ui) {
    let mut out = std::io::stdout().lock();
    for node in ui.access_tree() {
        let organza::Rect { x, y, w, h } = node.bounds;
        let on = |on: bool| if on { "yes" } else { "no" };
        let open = node.expanded.map_or("", on);
        let (role, label, selected) = (node.role, node.label.replace(['\t', '\n'], " "), on(node.selected));
        _ = writeln!(out, "{role:?}\t{label}\t{selected}\t{open}\t{:?}\t{x}\t{y}\t{w}\t{h}", node.value);
    }
    _ = writeln!(out, "end");
    _ = out.flush();
}

fn main() {
    let theme = if dark_appearance() { Theme::dark() } else { Theme::light() };
    let list = [("Air", 312), ("Bolero", 905), ("Canon", 274), ("Doina", 188), ("Elegy", 421), ("Fugue", 246)];
    let songs = Rc::new(Songs {
        list: RefCell::new(list.map(|(title, length)| (title.to_string(), length)).into()),
        repeat: Cell::new(false),
        by_length: Cell::new(false),
        falling: Cell::new(false),
        table: RefCell::default(),
    });
    if std::env::args().any(|arg| arg == "--driven") {
        std::thread::spawn(|| std::io::stdin().lines().map_while(Result::ok).for_each(|_| on_main(tell)));
    }
    let options = WindowOptions {
        title: "Songs".into(),
        width: 640.,
        height: 420.,
        clear: theme.background,
        menus: vec![menu(&songs)],
        ..Default::default()
    };
    run(options, move |ui| {
        let page = page(ui, &theme, &songs);
        ui.append(ui.root(), page);
        Box::new(())
    })
}
