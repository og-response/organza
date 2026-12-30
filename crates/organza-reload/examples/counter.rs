//! A page to change while it is open: `cargo run -p organza-reload --example counter`.
//!
//! Click a few times, then change a word, a colour or a size in `draw` and save this file. The count stays. When you add a
//! field to `State`, the app starts again by itself.

use organza::{El, FONT_SEMIBOLD, View, div, text};
use organza_desktop::{WindowOptions, dark_appearance, run};
use organza_widgets::Theme;

struct State {
    count: i32,
    name: String,
    theme: Theme,
}

fn draw(state: &State, view: &View<State>) -> El {
    let theme = &state.theme;
    let greeting = if state.name.is_empty() { "Hello".into() } else { format!("Hello, {}", state.name) };
    let buttons = div()
        .flex_row()
        .gap(8.)
        .child(theme.button("Take one").on_click(view.on(|state: &mut State| state.count -= 1)))
        .child(theme.primary_button("Add one").on_click(view.on(|state: &mut State| state.count += 1)));
    div()
        .size_full()
        .bg(theme.background)
        .flex_col()
        .items_center()
        .justify_center()
        .gap(16.)
        .child(text(greeting).text_size(theme.text_size).text_color(theme.muted))
        .child(text(state.count.to_string()).text_size(48.).font_weight(FONT_SEMIBOLD).text_color(theme.text))
        .child(buttons)
        .child(
            theme
                .text_field(&state.name)
                .placeholder("Your name")
                .w(220.)
                .on_change(view.on_text(|state: &mut State, name| state.name = name.into())),
        )
}

fn main() {
    let theme = if dark_appearance() { Theme::dark() } else { Theme::light() };
    let options = WindowOptions {
        title: "Counter".into(),
        width: 420.,
        height: 320.,
        clear: theme.background,
        ..Default::default()
    };
    run(options, move |ui| {
        let page = organza_reload::view!(ui, State { count: 0, name: String::new(), theme }, draw);
        ui.append(ui.root(), page.el());
        Box::new(())
    })
}
