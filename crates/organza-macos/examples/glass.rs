//! A window with the system's glass: its back shows what is behind it, and
//! the sidebar is a glass panel. `cargo run -p organza-macos --example glass`.

#[cfg(target_os = "macos")]
fn main() {
    use organza::{Color, FONT_SEMIBOLD, Glass, div, rgb, rgba, text};
    use organza_macos::{WindowOptions, dark_appearance};

    let dark = dark_appearance();
    let ink = if dark { rgb(0xf8fafc) } else { rgb(0x0f172a) };
    let clear = if dark { rgb(0x1e1e1e) } else { Color::WHITE };
    let options = WindowOptions { title: "Glass".into(), width: 720., height: 440., clear, ..Default::default() };
    organza_macos::run(options, move |ui| {
        let row = |label: &str| {
            div()
                .px(12.)
                .py(8.)
                .rounded(8.)
                .hover_bg(rgba(0x7f7f7f33))
                .transition(std::time::Duration::from_millis(120))
                .child(text(label).text_sm().text_color(ink))
        };
        let sidebar = div()
            .w(200.)
            .h_full()
            .p(12.)
            .flex_col()
            .gap(4.)
            .rounded(18.)
            .bg(rgba(0x7f7f7f22))
            .glass(Glass::Panel)
            .children(["Inbox", "Today", "Upcoming", "Archive"].map(row));
        let main = div().flex_1().p(24.).flex_col().gap(8.).children([
            text("System glass").text_xl().font_weight(FONT_SEMIBOLD).text_color(ink),
            text("The panel and the back of the window are macOS's own material.").text_color(ink),
        ]);
        let page = div().size_full().flex().p(12.).gap(12.).bg(clear).glass(Glass::Window).child(sidebar).child(main);
        ui.append(ui.root(), page);
        Box::new(())
    });
}

#[cfg(not(target_os = "macos"))]
fn main() {}
