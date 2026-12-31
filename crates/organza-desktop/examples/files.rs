//! A window of files with a header of its own: tabs in the title bar, a search, and tools that fold into a menu when
//! the window gets narrow. `cargo run -p organza-desktop --example files -- [dark]`.
//!
//! Pull the tabs along the row, close them by their cross or the middle button, and press the plus for another one.

use organza::{El, FONT_SEMIBOLD, Icon, IconId, Key, Menu, MenuItem, Slot, Ui, View, div, icon, icons, text};
use organza_desktop::{App, FrameInfo, WindowOptions, run};
use organza_widgets::{SearchOptions, StripOptions, StripTab, TabAct, Theme, Tool, WindowBarOptions};

const BACK: &str = r#"<svg viewBox="0 0 24 24"><polyline fill="none" stroke="black" stroke-width="2" points="14 6 8 12 14 18"/></svg>"#;
const LIST: &str =
    r#"<svg viewBox="0 0 24 24"><path fill="none" stroke="black" stroke-width="2" d="M4 7H20M4 12H20M4 17H20"/></svg>"#;

/// The names of the folders, and what is in each.
const FOLDERS: [(&str, &[(&str, &str)]); 4] = [
    ("Projects", &[("Harbour", "4 items"), ("Lighthouse", "12 items"), ("Plan.md", "8 KB"), ("Budget.csv", "31 KB")]),
    ("Pictures", &[("Coast", "48 items"), ("Night ferry.jpg", "2.4 MB"), ("Old road.jpg", "3.1 MB")]),
    ("Documents", &[("Letters", "9 items"), ("Contract.pdf", "184 KB"), ("Timetable for the summer.pdf", "96 KB")]),
    ("Downloads", &[("Font.zip", "1.2 MB")]),
];

#[derive(Clone)]
struct Pictures {
    folder: IconId,
    file: IconId,
    back: IconId,
    list: IconId,
}

#[derive(Clone)]
struct Files {
    /// The folders that are open, by their place in the list of all, and which of them shows.
    open: Vec<usize>,
    chosen: usize,
    query: String,
    has_sizes: bool,
}

impl Files {
    fn act(&mut self, act: TabAct) {
        match act {
            TabAct::Add => {
                self.open.push(self.open.len() % FOLDERS.len());
                self.chosen = self.open.len() - 1;
            }
            // The last one stays, as a window without a folder has nothing to show.
            TabAct::Close(_) if self.open.len() == 1 => {}
            act => act.apply(&mut self.open, &mut self.chosen),
        }
    }
}

fn page(theme: &Theme, pictures: &Pictures, search: &Slot, files: &Files, view: &View<Files>) -> El {
    let (folder, items) = FOLDERS[files.open[files.chosen]];
    let menu = {
        let (theme, view, count) = (theme.clone(), view.clone(), files.open.len());
        move |ui: &mut Ui, index: usize, at| {
            let close = {
                let view = view.clone();
                move |ui: &mut Ui| view.update(ui, |files| files.act(TabAct::Close(index)))
            };
            let others = {
                let view = view.clone();
                move |ui: &mut Ui| view.update(ui, |files| (files.open, files.chosen) = (vec![files.open[index]], 0))
            };
            let menu = Menu::new("Tab")
                .item(MenuItem::new("Close", close).enabled_when(move |_| count > 1))
                .item(MenuItem::new("Close the others", others).enabled_when(move |_| count > 1));
            theme.open_menu(ui, at, menu);
        }
    };
    let tabs = files.open.iter().map(|&at| {
        let (name, _) = FOLDERS[at];
        StripTab::new(name).icon(pictures.folder).hint(format!("/Users/ada/{name}"))
    });
    let mut act = view.on_value(|files: &mut Files, act| files.act(act));
    let tabs = theme.tab_strip(tabs, files.chosen, &StripOptions::default(), move |ui, done| match done {
        TabAct::Menu(index, at) => menu(ui, index, at),
        done => act(ui, done),
    });
    let header = theme.window_bar(div().px(6.).min_w_0().flex_row().child(tabs), &WindowBarOptions::default());

    let (sizes, shown) = (view.clone(), files.has_sizes);
    let say = |name: &'static str| MenuItem::new(name, move |_| println!("{name}"));
    let key = |words: &str| words.parse::<Key>().expect("a key");
    let tools = [
        Tool::new(say("Back").shortcut(key("cmd-["))).icon(pictures.back),
        Tool::new(
            MenuItem::new("Sizes", move |ui| sizes.update(ui, |files| files.has_sizes = !files.has_sizes))
                .checked_when(move |_| shown),
        )
        .icon(pictures.list),
        Tool::new(MenuItem::submenu(Menu::new("Sort by").item(say("Name")).item(say("Size")))),
        Tool::new(say("Share")),
        Tool::new(say("Compress")),
        Tool::new(say("Move to folder")),
    ];
    let options = SearchOptions {
        placeholder: format!("Search {folder}"),
        key: Some(key("cmd-f")),
        field: search.clone(),
        ..Default::default()
    };
    let field =
        theme.search_field(&files.query, &options, view.on_value(|files: &mut Files, words| files.query = words));
    let bar = theme
        .toolbar()
        .access_label("Files")
        .child(theme.tool_row(tools, "More"))
        .child(field)
        .child(theme.primary_button("New").on_click(|_, _| println!("New")));

    let query = files.query.to_lowercase();
    let found: Vec<El> = items
        .iter()
        .filter(|(name, _)| name.to_lowercase().contains(&query))
        .map(|&(name, size)| {
            let picture = if name.contains('.') { pictures.file } else { pictures.folder };
            div()
                .flex_row()
                .items_center()
                .gap(10.)
                .px(10.)
                .h(theme.control)
                .rounded(theme.radius)
                .hover_bg(theme.hover)
                .child(icon(picture).size(16.).text_color(theme.muted))
                .child(text(name).flex_1().min_w_0().truncate())
                .children(files.has_sizes.then(|| text(size).text_color(theme.muted)))
        })
        .collect();
    let list = if found.is_empty() {
        theme.empty_state("Nothing found", &format!("No file in {folder} has these letters in its name.")).flex_1()
    } else {
        div().flex_1().min_h_0().flex_col().p(10.).children(found)
    };
    div()
        .size_full()
        .flex_col()
        .bg(theme.background)
        .text_size(theme.text_size)
        .text_color(theme.text)
        .child(header)
        .child(bar)
        .child(text(folder).font_weight(FONT_SEMIBOLD).px(20.).pt(14.))
        .child(list)
        .child(theme.status_bar().child(text(format!("{} items", items.len()))))
}

/// The page, with the slot of its search.
fn build(ui: &mut Ui, theme: Theme) -> Slot {
    let mut picture = |svg| ui.add_icon(Icon::from_svg(svg).expect("a valid icon"));
    let pictures =
        Pictures { folder: picture(icons::FOLDER), file: picture(FILE), back: picture(BACK), list: picture(LIST) };
    let search = Slot::default();
    let field = search.clone();
    let files = Files { open: vec![0, 1, 2], chosen: 0, query: String::new(), has_sizes: true };
    let page = View::new(files, move |files, view| page(&theme, &pictures, &field, files, view));
    ui.append(ui.root(), page.el());
    search
}

const FILE: &str = r#"<svg viewBox="0 0 24 24"><path fill="none" stroke="black" stroke-width="2" d="M6 3H14L19 8V21H6ZM14 3V8H19"/></svg>"#;

struct Window(Slot);

impl App for Window {
    fn frame(&mut self, _: &mut Ui, _: &FrameInfo) {}

    fn key(&mut self, ui: &mut Ui, key: &Key) -> bool {
        let finds = key.command && key.name == "f";
        if let Some(field) = self.0.get().filter(|_| finds) {
            ui.focus(field);
        }
        finds
    }
}

fn main() -> std::io::Result<()> {
    let theme = if std::env::args().any(|arg| arg == "dark") { Theme::dark() } else { Theme::light() }.compact();
    let options = WindowOptions {
        title: "Files".into(),
        width: 860.,
        height: 420.,
        clear: theme.background,
        decorations: false,
        // In the middle of the bar, which is 40 high.
        window_buttons: Some((14., 13.)),
        min_size: Some((420., 260.)),
        ..Default::default()
    };
    run(options, move |ui| Box::new(Window(build(ui, theme))))
}
