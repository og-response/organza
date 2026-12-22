//! The widgets page in a window: `cargo run -p organza-windows --example window`.
//! It follows the system's light or dark appearance. Close the window to end it.

#[cfg(windows)]
fn main() {
    use organza::{El, Slot, Ui, div, text};
    use organza_widgets::Theme;
    use organza_windows::{WindowOptions, dark_appearance, run};

    /// Builds the widgets page under the root of `ui`.
    fn build(ui: &mut Ui, theme: &Theme) {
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
    }

    let theme = if dark_appearance() { Theme::dark() } else { Theme::light() };
    let options = WindowOptions {
        title: "Widgets".into(),
        width: 520.,
        height: 760.,
        clear: theme.background,
        ..Default::default()
    };
    run(options, move |ui| {
        build(ui, &theme);
        Box::new(())
    })
}

#[cfg(not(windows))]
fn main() {}
