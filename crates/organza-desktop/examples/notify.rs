//! Notifications: `cargo run -p organza-desktop --example notify`. The button asks the system to show one, and a click
//! on that comes back here. macOS shows them only of a program in an app bundle, as the guide tells.

use organza::{Notification, Slot, div, text};
use organza_desktop::{WindowOptions, dark_appearance, run};
use organza_widgets::Theme;

fn main() {
    let theme = if dark_appearance() { Theme::dark() } else { Theme::light() };
    let options = WindowOptions {
        title: "Notifications".into(),
        width: 360.,
        height: 180.,
        clear: theme.background,
        ..Default::default()
    };
    run(options, move |ui| {
        let words = Slot::default();
        let shown = words.clone();
        let button = theme.primary_button("Notify me").on_click(move |ui, _| {
            let Some(words) = shown.get() else { return };
            ui.set_text(words, "Waiting for a click");
            let lunch = Notification::new("Ada").text("Lunch at noon?").tag("lunch");
            ui.notify_with(lunch, move |ui| ui.set_text(words, "You clicked on it"));
        });
        let words = text("Nothing yet").text_size(theme.text_size).text_color(theme.text).slot(&words);
        let page = div().size_full().bg(theme.background).p(24.).flex_col().gap(14.).items_start();
        ui.append(ui.root(), page.child(words).child(button));
        Box::new(())
    })
}
