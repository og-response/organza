//! Every ready-made widget in its states, written to PNGs without a window:
//! `cargo run -p organza-macos --example widgets -- OUT.png [--dark]`. Four
//! sheets are written: OUT.png with a tooltip under the pointer, OUT-menu.png
//! with the select menu open, OUT-context.png with a context menu, and
//! OUT-dialog.png with a dialog open. A modal
//! overlay takes the pointer, so a tooltip closes when a menu or a dialog
//! opens, and each of those states needs its own sheet.

#[cfg(target_os = "macos")]
fn main() {
    use std::path::PathBuf;

    use organza::{El, Event, FONT_SEMIBOLD, Key, Menu, MenuItem, Slot, Ui, div, point, text};
    use organza_macos::WindowOptions;
    use organza_widgets::Theme;

    /// The state a sheet is drawn in.
    #[derive(Clone, Copy)]
    enum State {
        Tooltip,
        Select,
        Context,
        Dialog,
    }

    let args: Vec<String> = std::env::args().skip(1).collect();
    let path = PathBuf::from(args.first().expect("usage: widgets OUT.png [--dark]"));
    let theme = if args.iter().any(|a| a == "--dark") { Theme::dark() } else { Theme::light() };
    let options = WindowOptions {
        title: "Widgets".into(),
        width: 520.,
        height: 760.,
        clear: theme.background,
        max_fps: None,
        activate: false,
        ..Default::default()
    };
    let stem = path.file_stem().expect("a file name").to_string_lossy().into_owned();
    let states =
        [(State::Tooltip, ""), (State::Select, "-menu"), (State::Context, "-context"), (State::Dialog, "-dialog")];
    for (state, suffix) in states {
        let out = path.with_file_name(format!("{stem}{suffix}.png"));
        let theme = theme.clone();
        organza_macos::snapshot(&options, 2., 2, &out, move |ui| {
            build(ui, &theme, state);
            Box::new(())
        })
        .expect("write the PNG");
    }

    fn build(ui: &mut Ui, theme: &Theme, state: State) {
        let (tooltip_target, select) = (Slot::default(), Slot::default());
        let heading = |title: &str| text(title).text_size(theme.text_size - 2.).text_color(theme.muted);
        let rows: Vec<El> = (0..12)
            .map(|i| {
                let fill = if i % 2 == 0 { theme.surface } else { theme.hover };
                div()
                    .w_full()
                    .px(10.)
                    .py(6.)
                    .bg(fill)
                    .child(text(format!("Row {}", i + 1)).text_size(theme.text_size).text_color(theme.text))
            })
            .collect();
        let page = div()
            .size_full()
            .bg(theme.background)
            .p(24.)
            .flex_col()
            .gap(14.)
            .child(heading("Buttons"))
            .child(
                div()
                    .flex_row()
                    .gap(8.)
                    .items_center()
                    .child(theme.button("Cancel"))
                    .child(theme.primary_button("Save"))
                    .child(theme.tooltip(theme.button("Hover me").slot(&tooltip_target), "Copies the link")),
            )
            .child(heading("Text"))
            .child(theme.text_field("").placeholder("Name").w(260.))
            .child(theme.text_field("Ada Lovelace").w(260.))
            .child(heading("Toggles"))
            .child(
                div()
                    .flex_row()
                    .gap(24.)
                    .items_center()
                    .child(theme.checkbox("Notify me", true, |_, _| {}))
                    .child(theme.checkbox("Newsletter", false, |_, _| {})),
            )
            .child(
                div()
                    .flex_row()
                    .gap(24.)
                    .items_center()
                    .child(theme.switch(false, |_, _| {}))
                    .child(theme.switch(true, |_, _| {})),
            )
            .child(heading("Sliders"))
            .child(
                div()
                    .flex_col()
                    .gap(10.)
                    .child(theme.slider(0., |_, _| {}))
                    .child(theme.slider(0.4, |_, _| {}))
                    .child(theme.slider(1., |_, _| {})),
            )
            .child(heading("Select"))
            .child(theme.select(&["Small", "Medium", "Large"], 1, |_, _| {}).slot(&select))
            .child(heading("Scroll area"))
            .child(theme.scroll_area(div().flex_col().children(rows)).h(96.));
        ui.append(ui.root(), page);
        ui.prepare();

        match state {
            State::Tooltip => {
                let target = tooltip_target.get().expect("the button is mounted");
                let at = ui.bounds(target).expect("laid out");
                ui.dispatch(Event::MouseMove { pos: point(at.x + at.w / 2., at.y + at.h / 2.) });
            }
            State::Select => {
                let field = select.get().expect("the select is mounted");
                ui.focus(field);
                ui.key(&Key { name: "down".into(), ..Default::default() });
            }
            State::Context => {
                theme.open_menu(ui, point(160., 120.), note_menu());
                ui.key(&Key { name: "down".into(), ..Default::default() });
            }
            State::Dialog => {
                theme.open_dialog(ui, dialog_content(theme));
            }
        }
        ui.prepare();
    }

    fn note_menu() -> Menu {
        let item = |title: &str| MenuItem::new(title, |_: &mut Ui| {});
        let key = |name: &str, shift| Key { name: name.into(), command: true, shift, ..Default::default() };
        Menu::new("Note")
            .item(item("Open").shortcut(key("o", false)))
            .item(item("Open in a New Window").shortcut(key("o", true)))
            .separator()
            .item(item("Copy").shortcut(key("c", false)))
            .item(item("Paste").shortcut(key("v", false)).enabled_when(|_| false))
            .separator()
            .item(item("Delete").shortcut(key("backspace", false)).danger())
    }

    fn dialog_content(theme: &Theme) -> El {
        div()
            .flex_col()
            .gap(16.)
            .child(
                text("Delete this file?")
                    .text_size(theme.text_size + 5.)
                    .font_weight(FONT_SEMIBOLD)
                    .text_color(theme.text),
            )
            .child(text("This cannot be undone.").text_size(theme.text_size).text_color(theme.muted))
            .child(
                div()
                    .flex_row()
                    .gap(8.)
                    .justify_end()
                    .child(theme.button("Cancel"))
                    .child(theme.primary_button("Delete")),
            )
    }
}

#[cfg(not(target_os = "macos"))]
fn main() {}
