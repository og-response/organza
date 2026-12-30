//! The pictures of the website, drawn by Organza without a window:
//! `cargo run --release -p organza-macos --example site -- DIR`. Each picture is
//! written twice, light and dark. The code between `// sample: NAME` and
//! `// end` is what the website shows beside the picture of that name, so the
//! code on the site is code that compiles.

#[cfg(target_os = "macos")]
fn main() {
    pictures::write_all(&std::path::PathBuf::from(std::env::args().nth(1).expect("usage: site DIR")));
}

#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
mod pictures {
    use std::cell::RefCell;
    use std::f32::consts::TAU;
    use std::path::Path;
    use std::process::Command;
    use std::rc::Rc;
    use std::time::Duration;

    use organza::{
        App, Canvas, Color, EditCommand, El, Event, FONT_BOLD, FONT_SEMIBOLD, Fit, FrameInfo, GridCell, GridShape,
        Icon, Image, ImageId, Key, Menu, MenuItem, NodeId, Point, Role, Slot, Track, Ui, View, VirtualGrid,
        VirtualList, canvas, div, icon, icons, img, point, rgb, rgba, rich_text, span, text,
    };
    use organza_macos::{Headless, WindowOptions, load_image};
    use organza_markdown::{MarkdownStyle, MarkdownView};
    use organza_shell::queue;
    use organza_terminal::Terminal;
    use organza_widgets::{
        CalendarOptions, ColorOptions, Column, Date, DrawerSide, Table, Theme, Tone, Tree, TreeItem, Value,
    };

    // sample: theme
    fn light() -> Theme {
        Theme {
            background: rgb(0xeef2fc),
            surface: rgb(0xffffff),
            border: rgb(0xc3cdee),
            text: rgb(0x16235f),
            muted: rgb(0x5561a0),
            accent: rgb(0x2743d6),
            hover: rgb(0xe6ebfb),
            pressed: rgb(0xd3dbf6),
            focus: rgb(0xf5ae0a),
            radius: 8.,
            ..Theme::light()
        }
    }

    fn dark() -> Theme {
        Theme {
            background: rgb(0x151e4d),
            surface: rgb(0x1f2a63),
            border: rgb(0x44519a),
            text: rgb(0xeaefff),
            muted: rgb(0xa3aedf),
            accent: rgb(0xffc23d),
            on_accent: rgb(0x16235f),
            hover: rgb(0x2b377a),
            pressed: rgb(0x3a478f),
            focus: rgb(0x8fa2ff),
            radius: 8.,
            ..Theme::dark()
        }
    }
    // end

    fn palette(theme: &Theme) -> El {
        div()
            .flex_col()
            .gap(16.)
            .child(
                div()
                    .flex_row()
                    .gap(10.)
                    .items_center()
                    .child(theme.button("Cancel"))
                    .child(theme.primary_button("Save"))
                    .child(theme.switch(true, |_, _| {})),
            )
            .child(theme.text_field("Ada Lovelace").w(240.))
    }

    // sample: button
    fn buttons(theme: &Theme) -> El {
        div()
            .flex_row()
            .gap(10.)
            .child(theme.button("Cancel").transition(Duration::from_millis(120)))
            .child(
                theme.primary_button("Save").transition(Duration::from_millis(120)).on_click(|_, _| println!("saved")),
            )
            .child(theme.button("Archive").disabled(true).opacity(0.45))
    }
    // end

    // sample: icon-button
    fn note_tools(ui: &mut Ui, theme: &Theme) -> El {
        let mut tool = |svg: &str, name: &str| {
            let id = ui.add_icon(Icon::from_svg(svg).expect("a valid icon"));
            theme.tooltip(theme.icon_button(id, name), name)
        };
        let add = tool(icons::PLUS, "New note").bg(theme.surface).border_color(theme.border);
        div()
            .flex_row()
            .gap(6.)
            .child(add.on_click(|_, _| println!("new note")))
            .child(tool(icons::SEARCH, "Find"))
            .child(tool(icons::STAR, "Mark"))
            .child(tool(icons::DOWNLOAD, "Save as a file"))
    }
    // end

    // sample: text-field
    fn name_field(theme: &Theme) -> El {
        div().flex_col().gap(10.).child(theme.text_field("").placeholder("Name").w(260.)).child(
            theme
                .text_field("Ada Lovelace")
                .w(260.)
                .on_change(|ui, field| println!("now {:?}", ui.input_text(field)))
                .on_submit(|ui, field| println!("sent {:?}", ui.input_text(field))),
        )
    }
    // end

    // sample: text-area
    fn note(theme: &Theme) -> El {
        theme
            .text_area("Shot organza has threads of two colours.\nIt changes as it moves.")
            .max_h(200.)
            .on_change(|ui, area| println!("now {:?}", ui.input_text(area)))
    }
    // end

    // sample: checkbox
    fn notices(theme: &Theme) -> El {
        div()
            .flex_col()
            .gap(12.)
            .child(theme.checkbox("Notify me", true, |_, on| println!("notify: {on}")))
            .child(theme.checkbox("Send the newsletter", false, |_, _| {}))
    }
    // end

    // sample: switch
    fn wifi(theme: &Theme) -> El {
        let label = text("Wi-Fi").text_size(theme.text_size).text_color(theme.text);
        div()
            .w(240.)
            .flex_row()
            .items_center()
            .justify_between()
            .child(label)
            .child(theme.switch(true, |_, on| println!("Wi-Fi: {on}")))
    }
    // end

    // sample: slider
    fn volume(theme: &Theme) -> El {
        theme.slider(0.4, |_, value| println!("volume: {value}")).w(260.)
    }
    // end

    // sample: select
    fn sizes(theme: &Theme) -> El {
        theme.select(&["Small", "Medium", "Large"], 1, |_, index| println!("option {index}"))
    }
    // end

    // sample: menu
    fn open_note_menu(ui: &mut Ui, theme: &Theme, at: Point) {
        let copy = Key { name: "c".into(), command: true, ..Default::default() };
        let menu = Menu::new("Note")
            .item(MenuItem::new("Open", |_: &mut Ui| println!("open")))
            .item(MenuItem::new("Copy", |_: &mut Ui| println!("copy")).shortcut(copy))
            .separator()
            .item(MenuItem::new("Delete", |_: &mut Ui| println!("delete")).danger());
        theme.open_menu(ui, at, menu);
    }
    // end

    // sample: dialog
    fn ask_to_delete(ui: &mut Ui, theme: &Theme) {
        let title = text("Delete this file?").text_size(20.).font_weight(FONT_SEMIBOLD).text_color(theme.text);
        let note = text("This cannot be undone.").text_size(theme.text_size).text_color(theme.muted);
        let answers = div()
            .flex_row()
            .gap(8.)
            .justify_end()
            .child(theme.button("Cancel"))
            .child(theme.primary_button("Delete").on_click(|_, _| println!("deleted")));
        theme.open_dialog(ui, div().flex_col().gap(16.).child(title).child(note).child(answers));
    }
    // end

    // sample: tooltip
    fn copy_link(theme: &Theme) -> El {
        theme.tooltip(theme.button("Copy link"), "Copies the address of this page")
    }
    // end

    // sample: tabs
    fn settings(theme: &Theme) -> El {
        let line = |words: &str| text(words).text_size(theme.text_size).text_color(theme.muted);
        let general = div().pt(16.).child(theme.checkbox("Open at login", true, |_, _| {}));
        let keys = div().pt(16.).child(line("No keys are set."));
        let pages = [("General", general), ("Keys", keys), ("About", div().pt(16.).child(line("Version 1.0")))];
        theme.tabs(pages, 0, |_, page| println!("page {page}")).w(300.).h(110.)
    }
    // end

    // sample: segmented
    fn span_of_time(theme: &Theme) -> El {
        theme.segmented(&["Day", "Week", "Month"], 1, |_, chosen| println!("option {chosen}"))
    }
    // end

    // sample: radio-group
    fn reminders(theme: &Theme) -> El {
        let options = ["Every day", "Every week", "Never"];
        theme.radio_group(&options, 1, |_, chosen| println!("option {chosen}")).access_label("Remind me")
    }
    // end

    // sample: progress
    fn copying(theme: &Theme) -> El {
        let done = Value::new(0.4);
        let bar = theme.progress(&done).w(240.).access_label("Copying");
        // As the work goes on: `done.set(ui, 0.5)`.
        let looking = text("Looking for new mail").text_size(theme.text_size).text_color(theme.muted);
        let busy = div().flex_row().items_center().gap(10.).child(theme.spinner()).child(looking);
        div().flex_col().gap(24.).child(bar).child(busy)
    }
    // end

    // sample: meter
    fn space(theme: &Theme) -> El {
        let line = |words: &str| text(words).text_size(theme.text_size).text_color(theme.text);
        let part =
            |name: &str, bar: El| div().flex_col().gap(8.).child(line(name)).child(bar.access_label(name).w_full());
        let used = Value::new(212.);
        // Later: `used.set(ui, 230.)`.
        div()
            .w(260.)
            .flex_col()
            .gap(18.)
            .child(part("Disk, 212 of 500 GB", theme.meter(&used, 0. ..=500., 0. ..=450.)))
            .child(part("Battery, 12 %", theme.meter(12., 0. ..=100., 20. ..=100.)))
    }
    // end

    // sample: rolling-number
    fn sales(theme: &Theme, total: &Value<f64>) -> El {
        let label = text("Sold today").text_size(theme.text_size).text_color(theme.muted);
        // Later: `total.set(ui, 1286.5)`, and the digits roll to it.
        let number = theme.rolling_number(total, |v| format!("${v:.2}"));
        let number = number.text_size(44.).font_weight(FONT_SEMIBOLD).text_color(theme.text);
        div().flex_col().items_center().gap(6.).child(label).child(number)
    }
    // end

    // sample: skeleton
    fn loading(theme: &Theme) -> El {
        let lines = div().flex_1().flex_col().gap(10.).child(theme.skeleton().w(140.)).child(theme.skeleton());
        div()
            .role(Role::Progress)
            .access_label("Loading the message")
            .w(300.)
            .flex_row()
            .gap(14.)
            .child(theme.skeleton().size(44.).flex_shrink_0().rounded_full())
            .child(lines.child(theme.skeleton()).child(theme.skeleton().w(180.)))
    }
    // end

    // sample: callout
    fn notes(theme: &Theme) -> El {
        let full = theme.callout(Tone::Warning, "The disk is almost full", "12 GB of 500 GB are free.");
        let sent = theme.callout(Tone::Success, "", "Your report is on its way.");
        div()
            .w(380.)
            .flex_col()
            .gap(12.)
            .child(full.access_label("Warning").child(theme.button("Free space").on_click(|_, _| println!("clean up"))))
            .child(sent.access_label("Done"))
            .child(theme.callout(Tone::Danger, "", "The card was declined.").access_label("Error"))
            .child(theme.callout(Tone::Note, "", "Prices do not include tax.").access_label("Note"))
    }
    // end

    // sample: empty-state
    fn no_notes(theme: &Theme) -> El {
        let add = theme.primary_button("New note").on_click(|_, _| println!("new note"));
        theme.empty_state("No notes yet", "What you write stays on this computer.").child(add)
    }
    // end

    // sample: card
    fn delivery(theme: &Theme) -> El {
        let line = |words: &str| text(words).text_size(theme.text_size).text_color(theme.muted);
        theme
            .group_box("Delivery")
            .w(300.)
            .child(line("Ada Lovelace\n12 St James's Square, London"))
            .child(theme.checkbox("Leave it at the door", true, |_, _| {}))
    }
    // end

    // sample: divider
    fn folder(theme: &Theme) -> El {
        let words = |words: &str| text(words).text_size(theme.text_size).text_color(theme.text);
        let facts = div().flex_row().gap(14.).child(words("24 files")).child(theme.divider());
        div()
            .w(280.)
            .flex_col()
            .gap(12.)
            .child(words("Harbour"))
            .child(theme.divider())
            .child(facts.child(words("3 folders")).child(theme.divider()).child(words("48 MB")))
    }
    // end

    // sample: avatar
    fn people(photo: ImageId, theme: &Theme) -> El {
        div()
            .flex_row()
            .items_center()
            .gap(14.)
            .child(theme.avatar("Ada Lovelace", None))
            .child(theme.avatar("Grace Hopper", Some(photo)))
            .child(theme.avatar("Alan Turing", None).size(64.).text_size(24.))
    }
    // end

    // sample: badge
    fn states(theme: &Theme) -> El {
        div()
            .flex_row()
            .items_center()
            .gap(10.)
            .child(theme.badge("Draft", Tone::Note))
            .child(theme.badge("Paid", Tone::Success))
            .child(theme.badge("Due today", Tone::Warning))
            .child(theme.badge("3", Tone::Danger).access_label("3 unread messages"))
    }
    // end

    // sample: key-cap
    fn shortcuts(theme: &Theme) -> El {
        let row = |name: &str, keys: &[&str]| {
            let caps = keys.iter().map(|key| theme.key_cap(&key.parse().expect("a key")));
            let name = text(name).text_size(theme.text_size).text_color(theme.text);
            div().flex_row().items_center().justify_between().child(name).child(div().flex_row().gap(4.).children(caps))
        };
        div()
            .w(240.)
            .flex_col()
            .gap(10.)
            .child(row("New note", &["cmd-n"]))
            .child(row("Find in all notes", &["cmd-shift-f"]))
            .child(row("Move the note", &["up", "down"]))
    }
    // end

    // sample: accordion
    fn questions(theme: &Theme) -> El {
        let answer = |words: &str| text(words).text_size(theme.text_size).text_color(theme.muted);
        let sections = [
            ("When does it arrive?", answer("Within three working days.")),
            ("Can I send it back?", answer("Yes, for 30 days.")),
            ("How do I pay?", answer("By card or by invoice.")),
        ];
        theme.accordion(sections, Some(1), |_, open| println!("open: {open:?}")).w(300.)
    }
    // end

    // sample: popover
    fn filter(theme: &Theme) -> El {
        let t = theme.clone();
        theme.button("Filter").on_click(move |ui, button| {
            let content = div()
                .flex_col()
                .gap(12.)
                .child(t.checkbox("Only unread", true, |_, _| {}))
                .child(t.checkbox("With files", false, |_, _| {}));
            t.open_popover(ui, button, content);
        })
    }
    // end

    // sample: drawer
    fn open_places(ui: &mut Ui, theme: &Theme) {
        let places = ["Inbox", "Sent", "Archive"].map(|place| theme.button(place));
        theme.open_drawer(ui, DrawerSide::Left, div().flex_col().gap(8.).children(places));
    }
    // end

    // sample: toast
    fn delete_button(theme: &Theme) -> El {
        let toasts = theme.toasts();
        theme.button("Delete").on_click(move |ui, _| {
            toasts.show(ui, "Copied to the archive");
            toasts.show_with(ui, "Message deleted", "Undo", |_| println!("back again"));
        })
    }
    // end

    // sample: number-field
    fn copies(theme: &Theme) -> El {
        theme.number_field(2., 1. ..=99., 1., |_, copies| println!("{copies} copies")).access_label("Copies")
    }
    // end

    // sample: combobox
    fn country(theme: &Theme) -> El {
        let countries = ["Argentina", "Austria", "Brazil", "Canada", "Denmark", "Finland", "Japan", "Kenya", "Norway"];
        theme.combobox(&countries, 4, |_, index| println!("country {index}")).access_label("Country")
    }
    // end

    // sample: date-picker
    fn departure(theme: &Theme) -> El {
        let options = CalendarOptions { today: Date::new(2026, 12, 29), ..Default::default() };
        theme.date_picker(Date::new(2027, 1, 14), &options, |_, date| println!("leaves on {date}"))
    }
    // end

    // sample: calendar
    fn month(theme: &Theme) -> El {
        let options =
            CalendarOptions { today: Date::new(2026, 12, 29), first: Date::new(2026, 12, 7), ..Default::default() };
        theme.calendar(Date::new(2026, 12, 18), &options, |_, date| println!("{date}"))
    }
    // end

    // sample: color-picker
    fn ribbon(theme: &Theme) -> El {
        let ready = [0x2743d6, 0xf5ae0a, 0xd9364f, 0x1f9d6b, 0x7a4fd0, 0x17191f].map(rgb).to_vec();
        let options = ColorOptions { opacity: true, ready, ..Default::default() };
        theme.color_picker(rgb(0x2743d6), &options, |_, color| println!("a ribbon in {color}"))
    }
    // end

    // sample: code-editor
    const GREETING: &str = r#"use std::collections::BTreeMap;

/// How often each word is in `text`.
fn words(text: &str) -> BTreeMap<&str, usize> {
    let mut count = BTreeMap::new();
    for word in text.split_whitespace() {
        *count.entry(word).or_default() += 1;
    }
    count
}

fn main() {
    let found = words("warp and weft and warp");
    println!("{} words", found.len()); // 3
}
"#;

    fn source(theme: &Theme) -> El {
        let editor = theme.code_editor("rust", GREETING);
        editor.on_change(|_, editor| println!("{} lines", editor.line_count())).el().w(480.).h(300.)
    }
    // end

    // sample: terminal
    /// `shell()` as the command gives the shell of the user.
    fn console(theme: &Theme, command: Command) -> Terminal {
        Terminal::run(theme, command)
            .on_title(|_, title| println!("{title}"))
            .on_exit(|_, end| println!("the program has ended: {end:?}"))
    }
    // end

    /// What stands in the terminal of the picture. The program then waits, as a shell does.
    const SESSION: &str = r"printf '\033[1;32m~/src/loom\033[m \033[36mmain\033[m $ cargo test
\033[1;32m   Compiling\033[m loom v0.3.0
\033[1;33mwarning\033[m\033[1m: unused variable: `weft`\033[m
\033[1;34m  --> \033[msrc/cloth.rs:41:9
\033[1;32m     Running\033[m unittests src/lib.rs

running 3 tests
test warp::threads_are_even ... \033[32mok\033[m
test weft::goes_over_and_under ... \033[32mok\033[m
test cloth::has_no_holes ... \033[32mok\033[m

test result: \033[32mok\033[m. 3 passed; 0 failed
\033[1;32m~/src/loom\033[m \033[36mmain\033[m $ '; read answer";

    // sample: table
    fn files(theme: &Theme) -> Table {
        let mut files = vec![
            ("Budget.numbers", 312, "Table"),
            ("Contract.pdf", 1840, "Document"),
            ("Harbour.jpg", 6125, "Picture"),
            ("Letter.md", 4, "Text"),
            ("Minutes.md", 11, "Text"),
        ];
        files.extend((1..200).map(|_| ("Scan.png", 940, "Picture")));
        let count = files.len();
        let shown = Rc::new(RefCell::new(files));
        let sorted = shown.clone();
        let columns = [Column::new("Name", 180.), Column::new("Size, kB", 100.).right(), Column::new("Kind", 100.)];
        theme
            .table(columns, count, move |row, column| match (column, shown.borrow()[row]) {
                (0, (name, ..)) => name.to_string(),
                (1, (_, size, _)) => size.to_string(),
                (_, (.., kind)) => kind.to_string(),
            })
            .on_sort(move |_, column, down| {
                let mut files = sorted.borrow_mut();
                match column {
                    0 => files.sort_by_key(|file| file.0),
                    1 => files.sort_by_key(|file| file.1),
                    _ => files.sort_by_key(|file| file.2),
                }
                if down {
                    files.reverse();
                }
            })
            .on_open(|_, row| println!("open row {row}"))
    }
    // end

    // sample: tree
    fn project(theme: &Theme) -> Tree {
        let widgets =
            TreeItem::new(3, "widgets").open().child(TreeItem::new(4, "button.rs")).child(TreeItem::new(5, "tree.rs"));
        let src = TreeItem::new(1, "src").open().child(TreeItem::new(2, "main.rs")).child(widgets);
        let tests = TreeItem::new(6, "tests").child(TreeItem::new(7, "all.rs"));
        theme.tree([src, tests, TreeItem::new(8, "Cargo.toml")]).on_open(|_, id| println!("open {id}"))
    }
    // end

    // sample: split-pane
    fn mail(theme: &Theme) -> El {
        let part = |words: &str| div().p(12.).child(text(words).text_size(theme.text_size).text_color(theme.text));
        theme
            .split_row(part("Inbox"), part("Drag the line, or use Left and Right."), 110., 80. ..=200., |_, width| {
                println!("the sidebar is {width} wide");
            })
            .size_full()
    }
    // end

    // sample: command-palette
    fn open_commands(ui: &mut Ui, theme: &Theme) {
        let menu = Menu::new("Commands")
            .item(MenuItem::new("New note", |_| println!("new")).shortcut("cmd-n".parse().expect("a key")))
            .item(MenuItem::new("Open file", |_| println!("open")).shortcut("cmd-o".parse().expect("a key")))
            .item(MenuItem::new("Open recent", |_| println!("recent")))
            .item(MenuItem::new("Print", |_| println!("print")).shortcut("cmd-p".parse().expect("a key")))
            .item(MenuItem::new("Delete note", |_| println!("delete")).danger());
        theme.open_palette(ui, menu, "Type a command");
    }
    // end

    // sample: scroll-area
    fn threads(theme: &Theme) -> El {
        let row = |i: usize| {
            let label = text(format!("Thread {}", i + 1)).text_size(theme.text_size).text_color(theme.text);
            div().px(12.).py(7.).child(label)
        };
        theme.scroll_area(div().flex_col().children((0..40).map(row))).w(260.).h(150.).bg(theme.surface).rounded(8.)
    }
    // end

    // sample: text
    fn samples(theme: &Theme) -> El {
        div()
            .flex_col()
            .gap(10.)
            .text_color(theme.text)
            .child(text("Bold, 22 px").text_size(22.).font_weight(FONT_BOLD))
            .child(text("1,234.00 and 5,678.90 line up").tabular_numbers())
            .child(text("Two lines at most, then an ellipsis when there is more text than room").w(260.).line_clamp(2))
            .child(text("Quarterly report, third draft.pdf").truncate_middle().w(180.))
            .child(text("Emoji keep their colours 🧵🪡").italic())
    }
    // end

    // sample: rich-text
    fn paragraph(theme: &Theme) -> El {
        rich_text([
            span("One paragraph can hold "),
            span("bold").font_weight(FONT_BOLD),
            span(", "),
            span("italic").italic(),
            span(", "),
            span("coloured").text_color(theme.accent),
            span(", "),
            span("underlined").underline(),
            span(" and "),
            span("highlighted").bg(rgba(0xf5ae0a55)),
            span(" words, and still wrap as one text."),
        ])
        .text_size(17.)
        .line_height(27.)
        .text_color(theme.text)
        .w(320.)
    }
    // end

    // sample: markdown
    const ANSWER: &str = "### Reading a file\n\n`load` returns an **empty list** when there is no file.\n\n\
        ```rust\nfn load(path: &Path) -> Vec<String> {\n    read(path).unwrap_or_default() // no error\n}\n```\n\n\
        | Case | Lines |\n|:--|--:|\n| No file | 0 |\n| Notes | 128 |\n";

    fn answer(ui: &mut Ui, theme: &Theme) -> MarkdownView {
        let mut view = MarkdownView::new(MarkdownStyle::new(theme));
        let page = div().size_full().p(28.).child(view.build(ANSWER));
        ui.append(ui.root(), page);
        view // keep it, and call `view.set(ui, &longer)` as the text streams in
    }
    // end

    // sample: icons
    fn icon_row(ui: &mut Ui, theme: &Theme) -> El {
        let names = [icons::SEARCH, icons::STAR, icons::FOLDER, icons::MAIL, icons::BOLT, icons::SPARKLE];
        let row = names.map(|svg| {
            let id = ui.add_icon(Icon::from_svg(svg).expect("a valid icon"));
            icon(id).size(32.).text_color(theme.accent)
        });
        div().flex_row().gap(20.).children(row)
    }
    // end

    // sample: image
    fn photos(photo: ImageId, theme: &Theme) -> El {
        div()
            .flex_row()
            .gap(16.)
            .items_center()
            .child(img(photo).w(96.).h(96.).rounded_full().object_fit(Fit::Cover))
            .child(img(photo).w(190.).h(120.).rounded(12.).object_fit(Fit::Cover).border(2.).border_color(theme.border))
    }
    // end

    // sample: canvas
    fn chart(theme: &Theme) -> El {
        let (line, fill) = (theme.accent, theme.accent.opacity(0.16));
        canvas(move |c: &mut Canvas| {
            let (w, h) = (c.size.w, c.size.h);
            let values = [0.30, 0.42, 0.36, 0.58, 0.52, 0.74, 0.66, 0.90];
            let points: Vec<Point> =
                values.iter().enumerate().map(|(i, v)| point(w * i as f32 / 7., h * (1. - v))).collect();
            c.area(&points, h, fill);
            c.polyline(&points, 3., line);
        })
        .w(300.)
        .h(130.)
    }
    // end

    // sample: effects
    fn cards() -> El {
        let card = || div().w(120.).h(90.).rounded(16.);
        div()
            .flex_row()
            .gap(28.)
            .child(card().bg(Color::WHITE).shadow(rgba(0x16235f33), point(0., 10.), 24., -4.))
            .child(card().bg_gradient(135., rgb(0x2743d6), rgb(0xf5ae0a)))
            .child(card().bg(rgb(0xf5ae0a)).rotate(-8.).shadow(rgba(0xf5ae0a88), point(0., 0.), 22., 2.))
    }
    // end

    // sample: grid
    fn dashboard(theme: &Theme) -> El {
        let cell = |name: &str| {
            let label = text(name).text_size(14.).text_color(theme.text);
            div().bg(theme.surface).rounded(8.).p(12.).child(label)
        };
        div()
            .w(380.)
            .h(210.)
            .gap(10.)
            .grid_columns([Track::Px(110.), Track::Fr(1.), Track::Fr(1.)])
            .grid_rows([Track::Px(56.)])
            .child(cell("Menu").row_span(3))
            .child(cell("Totals").col_span(2))
            .child(cell("Sales"))
            .child(cell("Stock"))
            .child(cell("Orders").col_span(2))
    }
    // end

    // sample: virtual-list
    struct Inbox {
        theme: Theme,
        list: VirtualList,
    }

    impl Inbox {
        fn new(ui: &mut Ui, theme: Theme) -> Inbox {
            let view = div().size_full().overflow_y_scroll();
            let container: NodeId = ui.append(ui.root(), view).expect("the root is live");
            Inbox { theme, list: VirtualList::new(ui, container, 100_000, 44.) }
        }
    }

    impl App for Inbox {
        fn frame(&mut self, ui: &mut Ui, _: &FrameInfo) {
            let theme = &self.theme;
            self.list.update(ui, &mut |_, index| {
                let fill = if index % 2 == 0 { theme.surface } else { theme.background };
                let label = text(format!("Message {} of 100,000", index + 1)).text_size(15.).text_color(theme.text);
                div().h(44.).px(18.).flex_row().items_center().bg(fill).child(label)
            });
        }
    }
    // end

    // sample: virtual-grid
    struct Shelf {
        /// The title of each cell is what the app keeps for it.
        grid: VirtualGrid<Slot>,
        theme: Theme,
    }

    impl Shelf {
        fn new(ui: &mut Ui, theme: Theme) -> Shelf {
            let body = Slot::default();
            let view = div().size_full().overflow_y_scroll().child(div().role(Role::List).slot(&body));
            ui.append(ui.root(), view);
            let shape = GridShape::columns(110., 64.).gap(10.).padding(16., 16., 16.);
            let mut grid = VirtualGrid::new(body.get().expect("the root is live"), shape);
            grid.set_count(100_000);
            Shelf { grid, theme }
        }
    }

    impl App for Shelf {
        fn frame(&mut self, ui: &mut Ui, _: &FrameInfo) {
            let theme = &self.theme;
            let mut make = |_: &mut Ui| {
                let title = Slot::default();
                let label = text("").truncate().text_size(14.).text_color(theme.text).slot(&title);
                (div().role(Role::ListItem).p(12.).rounded(8.).bg(theme.surface).child(label), title)
            };
            let mut fill = |ui: &mut Ui, cell: &mut GridCell<Slot>| {
                let title = cell.state.get().expect("the cell is live");
                ui.set_text(title, &format!("Swatch {}", cell.index + 1));
            };
            self.grid.update(ui, &mut make, &mut fill);
        }
    }
    // end

    // sample: counter
    struct Counter {
        count: i32,
        theme: Theme,
    }

    fn draw(state: &Counter, view: &View<Counter>) -> El {
        let theme = &state.theme;
        let add = view.on(|state: &mut Counter| state.count += 1);
        div()
            .size_full()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(16.)
            .child(text(state.count.to_string()).text_size(48.).text_color(theme.text))
            .child(theme.primary_button("Add one").on_click(add))
    }

    fn counter(ui: &mut Ui, theme: Theme) {
        ui.append(ui.root(), View::new(Counter { count: 0, theme }, draw).el());
    }
    // end

    // sample: cloth
    /// One veil: its left edge, its width, how many pleats it has and where they start.
    struct Veil {
        left: f32,
        width: f32,
        pleats: f32,
        phase: f32,
        warp: Color,
        weft: Color,
    }

    impl Veil {
        /// Where the thread at `u` across and `v` down hangs, and how far it is turned from us, -1 to 1.
        fn at(&self, u: f32, v: f32, h: f32) -> (Point, f32) {
            let turn = TAU * self.pleats * u + self.phase + 1.4 * v + 0.9 * (3.1 * v + 5. * u).sin();
            let open = 0.25 + 0.75 * v;
            let slow = (TAU * (0.7 * u + 0.35 * v) + self.phase).sin();
            let x = self.left + self.width * (u + 0.86 * open * turn.sin() / (TAU * self.pleats) + 0.05 * v * slow);
            let y = h * (1.12 * v - 0.06) + 16. * open * turn.cos() + 20. * slow;
            (point(x, y), turn.cos())
        }

        fn draw(&self, c: &mut Canvas) {
            let h = c.size.h;
            let (across, down) = (300, 48);
            for i in 0..across {
                let (u, next) = (i as f32 / across as f32, (i + 1) as f32 / across as f32);
                for j in 0..down {
                    let (v, below) = (j as f32 / down as f32, (j + 1) as f32 / down as f32);
                    let (a, turned) = self.at(u, v, h);
                    let corners = [a, self.at(next, v, h).0, self.at(next, below, h).0, self.at(u, below, h).0];
                    // Shot silk: the warp shows on one side of a pleat, the weft on the other.
                    let (colour, share) = if turned > 0. { (self.warp, turned) } else { (self.weft, -turned) };
                    c.quad(corners, colour.opacity(0.04 + 0.30 * share * share));
                }
            }
            for i in 0..=420 {
                let u = i as f32 / 420.;
                let thread: Vec<Point> = (0..=40).map(|j| self.at(u, j as f32 / 40., h).0).collect();
                c.polyline(&thread, 0.6, self.warp.opacity(0.30));
            }
            for j in 0..=170 {
                let v = j as f32 / 170.;
                let thread: Vec<Point> = (0..=260).map(|i| self.at(i as f32 / 260., v, h).0).collect();
                c.polyline(&thread, 0.5, self.weft.opacity(0.13));
            }
        }
    }

    fn cloth(gold: Color, blue: Color) -> El {
        canvas(move |c: &mut Canvas| {
            let w = c.size.w;
            Veil { left: 0.45 * w, width: 0.60 * w, pleats: 6., phase: 0.6, warp: blue, weft: gold }.draw(c);
            Veil { left: 0.66 * w, width: 0.46 * w, pleats: 3.4, phase: 2.4, warp: gold, weft: blue }.draw(c);
        })
        .size_full()
    }
    // end

    fn key(name: &str) -> Key {
        Key { name: name.into(), ..Default::default() }
    }

    /// A page with `el` in its middle.
    fn stage(ui: &mut Ui, el: El) {
        let page = div().size_full().flex_col().items_center().justify_center().child(el);
        ui.append(ui.root(), page);
    }

    /// The square of `side` pixels of `from` whose corner is at `x` and `y`.
    fn cut(from: &Image, x: usize, y: usize, side: usize) -> Image {
        let start = |row: usize| ((y + row) * from.width as usize + x) * 4;
        let pixels: Vec<u8> = (0..side).flat_map(|row| &from.pixels[start(row)..][..side * 4]).copied().collect();
        Image::new(side as u32, side as u32, pixels).expect("it is within the picture")
    }

    fn write(dir: &Path, name: &str, size: (f64, f64), clear: Color, build: impl FnOnce(&mut Ui) -> Box<dyn App>) {
        write_after(dir, name, size, clear, build, |_| {});
    }

    /// Writes `DIR/NAME.png` after two frames, with `act` between them.
    fn write_after(
        dir: &Path,
        name: &str,
        size: (f64, f64),
        clear: Color,
        build: impl FnOnce(&mut Ui) -> Box<dyn App>,
        act: impl FnOnce(&mut Ui),
    ) {
        write_moving(dir, name, size, clear, build, act, 1);
    }

    /// Writes `DIR/NAME.png` as it is `frames` frames after `act`, at 60 a second.
    fn write_moving(
        dir: &Path,
        name: &str,
        (width, height): (f64, f64),
        clear: Color,
        build: impl FnOnce(&mut Ui) -> Box<dyn App>,
        act: impl FnOnce(&mut Ui),
        frames: u32,
    ) {
        let options = WindowOptions { width, height, clear, ..Default::default() };
        let mut app = Headless::new(&options, 2., build).expect("a Metal device");
        app.frame();
        act(app.ui());
        (0..frames).for_each(|_| app.frame());
        app.save(&dir.join(format!("{name}.png"))).expect("write the PNG");
    }

    pub fn write_all(dir: &Path) {
        std::fs::create_dir_all(dir).expect("make the folder");
        for (tone, theme, page, gold, blue) in [
            ("light", light(), rgb(0xffffff), rgb(0xf5ae0a), rgb(0x2743d6)),
            ("dark", dark(), rgb(0x0c1338), rgb(0xffc23d), rgb(0x6f86ff)),
        ] {
            let t = &theme;
            let named = |name: &str| format!("{name}-{tone}");
            let clear = theme.background;
            write(dir, &named("cloth"), (1600., 760.), page, |ui| {
                ui.append(ui.root(), cloth(gold, blue));
                Box::new(())
            });
            type Make = fn(&Theme) -> El;
            let plain: [(&str, (f64, f64), Make); 39] = [
                ("theme", (400., 200.), palette),
                ("button", (400., 140.), buttons),
                ("text-field", (400., 180.), name_field),
                ("text-area", (400., 180.), note),
                ("checkbox", (400., 150.), notices),
                ("switch", (400., 120.), wifi),
                ("slider", (400., 120.), volume),
                ("tooltip", (400., 160.), copy_link),
                ("scroll-area", (400., 200.), threads),
                ("text", (400., 260.), samples),
                ("rich-text", (400., 180.), paragraph),
                ("canvas", (400., 200.), chart),
                ("effects", (520., 200.), |_| cards()),
                ("grid", (440., 260.), dashboard),
                ("select", (400., 230.), sizes),
                ("tabs", (400., 190.), settings),
                ("segmented", (400., 120.), span_of_time),
                ("radio-group", (400., 170.), reminders),
                ("progress", (400., 150.), copying),
                ("meter", (400., 170.), space),
                ("skeleton", (400., 170.), loading),
                ("callout", (440., 300.), notes),
                ("empty-state", (440., 230.), no_notes),
                ("card", (400., 210.), delivery),
                ("divider", (400., 150.), folder),
                ("badge", (400., 110.), states),
                ("key-cap", (400., 170.), shortcuts),
                ("accordion", (400., 230.), questions),
                ("popover", (400., 190.), filter),
                ("toast", (440., 220.), delete_button),
                ("number-field", (400., 120.), copies),
                ("combobox", (400., 230.), country),
                ("date-picker", (400., 400.), departure),
                ("calendar", (400., 320.), month),
                ("color-picker", (400., 410.), ribbon),
                ("code-editor", (520., 340.), source),
                ("table", (460., 260.), |t| {
                    let table = files(t);
                    table.el().w(420.).h(210.)
                }),
                ("tree", (400., 260.), |t| project(t).el().w(260.).h(220.).bg(t.surface).rounded(t.radius)),
                ("split-pane", (440., 200.), |t| {
                    let frame = div().w(400.).h(150.).bg(t.surface).border(1.).border_color(t.border).rounded(t.radius);
                    frame.overflow_hidden().child(mail(t))
                }),
            ];
            for (name, size, make) in plain {
                let slot = Slot::default();
                let el = make(t).slot(&slot);
                let find = slot.clone();
                write_after(
                    dir,
                    &named(name),
                    size,
                    clear,
                    |ui| {
                        if ["select", "popover", "toast", "combobox", "date-picker", "color-picker"].contains(&name) {
                            // Near the top, so that what it opens fits under it.
                            ui.append(ui.root(), div().size_full().pt(28.).flex_col().items_center().child(el));
                        } else {
                            stage(ui, el);
                        }
                        Box::new(())
                    },
                    |ui| match name {
                        "tooltip" => {
                            ui.dispatch(Event::MouseMove { pos: point(200., 80.) });
                        }
                        "table" | "tree" => {
                            let row = |index| ui.access_tree().into_iter().find(|n| n.index == Some(index));
                            let row = row(if name == "table" { 2 } else { 4 }).expect("a row in view").bounds;
                            let pos = point(row.x + 90., row.y + 10.);
                            ui.dispatch(Event::MouseDown { pos });
                            ui.dispatch(Event::MouseUp { pos });
                        }
                        "code-editor" => {
                            let editor = ui.bounds(find.get().expect("mounted")).expect("laid out");
                            // From the word `count` to a letter two lines below it.
                            let (from, to) =
                                (point(editor.x + 108., editor.y + 98.), point(editor.x + 190., editor.y + 138.));
                            ui.dispatch(Event::MouseDown { pos: from });
                            ui.dispatch(Event::MouseMove { pos: to });
                            ui.dispatch(Event::MouseUp { pos: to });
                        }
                        "select" | "popover" | "toast" | "combobox" | "date-picker" | "color-picker" => {
                            // What comes is in its place in the next frame.
                            ui.set_reduced_motion(true);
                            // By hand: a menu that a key opened shows the focus on the chosen option.
                            let field = find.get().expect("the widget is mounted");
                            let pos = ui.bounds(field).expect("laid out").center();
                            ui.dispatch(Event::MouseDown { pos });
                            ui.dispatch(Event::MouseUp { pos });
                        }
                        _ => {}
                    },
                );
            }
            let mut session = Command::new("/bin/sh");
            session.args(["-c", SESSION]);
            let terminal = console(t, session);
            write_after(
                dir,
                &named("terminal"),
                (520., 340.),
                clear,
                |ui| {
                    stage(ui, terminal.el().w(480.).h(300.));
                    Box::new(())
                },
                |ui| {
                    terminal.focus(ui);
                    while !terminal.text().ends_with('$') {
                        std::thread::sleep(Duration::from_millis(5));
                        queue::take(ui.window_id()).into_iter().for_each(|job| job(ui));
                    }
                },
            );
            // Caught on the way from one number to the next.
            let total = Value::new(1284.25);
            write_moving(
                dir,
                &named("rolling-number"),
                (400., 180.),
                clear,
                |ui| {
                    stage(ui, sales(t, &total));
                    Box::new(())
                },
                |ui| total.set(ui, 1286.5),
                6,
            );
            write_after(
                dir,
                &named("command-palette"),
                (560., 290.),
                clear,
                |_| Box::new(()),
                |ui| {
                    open_commands(ui, t);
                    ui.edit(EditCommand::Insert("o".into()));
                },
            );
            write_after(
                dir,
                &named("menu"),
                (400., 220.),
                clear,
                |_| Box::new(()),
                |ui| {
                    open_note_menu(ui, t, point(100., 34.));
                    ui.key(&key("down"));
                },
            );
            write_after(dir, &named("dialog"), (440., 280.), clear, |_| Box::new(()), |ui| ask_to_delete(ui, t));
            write_after(
                dir,
                &named("drawer"),
                (520., 260.),
                clear,
                |_| Box::new(()),
                |ui| {
                    ui.set_reduced_motion(true);
                    open_places(ui, t);
                },
            );
            write(dir, &named("markdown"), (520., 400.), clear, |ui| {
                answer(ui, t);
                Box::new(())
            });
            write(dir, &named("icons"), (400., 130.), clear, |ui| {
                let row = icon_row(ui, t);
                stage(ui, row);
                Box::new(())
            });
            write_after(
                dir,
                &named("icon-button"),
                (400., 150.),
                clear,
                |ui| {
                    let row = note_tools(ui, t);
                    stage(ui, row);
                    Box::new(())
                },
                |ui| {
                    ui.dispatch(Event::MouseMove { pos: point(180., 75.) });
                },
            );
            let picture = dir.join(format!("cloth-{tone}.png"));
            write(dir, &named("image"), (400., 180.), clear, |ui| {
                let photo = ui.add_image(load_image(&picture).expect("the picture of the cloth"));
                stage(ui, photos(photo, t));
                Box::new(())
            });
            write(dir, &named("avatar"), (400., 140.), clear, |ui| {
                let photo = ui.add_image(cut(&load_image(&picture).expect("the picture of the cloth"), 2050, 500, 640));
                stage(ui, people(photo, t));
                Box::new(())
            });
            write(dir, &named("virtual-list"), (400., 240.), clear, |ui| Box::new(Inbox::new(ui, theme.clone())));
            write(dir, &named("virtual-grid"), (420., 240.), clear, |ui| Box::new(Shelf::new(ui, theme.clone())));
            write(dir, &named("counter"), (320., 200.), clear, |ui| {
                counter(ui, theme.clone());
                Box::new(())
            });
        }
    }
}
